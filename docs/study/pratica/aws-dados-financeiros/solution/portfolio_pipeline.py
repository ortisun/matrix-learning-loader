#!/usr/bin/env python3
"""Pipeline local de referência para o caso de carteira fictícia.

Não chama AWS, Kubernetes, rede ou serviços externos. A biblioteca padrão é
suficiente para tornar as decisões de dados e de risco observáveis.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import math
from collections import defaultdict
from decimal import Decimal
from pathlib import Path


TRADE_FIELDS = [
    "event_id",
    "batch_id",
    "event_time",
    "source",
    "desk",
    "symbol",
    "side",
    "quantity",
    "price",
    "fee",
    "currency",
]


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--config", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    return parser.parse_args()


def write_json(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def write_csv(path: Path, fieldnames: list[str], rows: list[dict[str, object]]) -> None:
    with path.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        writer.writerows(rows)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def ingest_trades(input_dir: Path, config: dict[str, object]):
    accepted: list[dict[str, str]] = []
    quarantine: list[dict[str, str]] = []
    seen_events: set[str] = set()
    rows_read = 0

    for path in sorted((input_dir / "lotes").glob("*.csv")):
        with path.open(newline="") as handle:
            for row in csv.DictReader(handle):
                rows_read += 1
                annotated = {**row, "source_file": f"lotes/{path.name}"}
                if row["event_id"] in seen_events:
                    quarantine.append({**annotated, "reason": "duplicate_event"})
                    continue
                seen_events.add(row["event_id"])
                if row["event_time"] > config["cutoff_timestamp"]:
                    quarantine.append({**annotated, "reason": "after_cutoff"})
                    continue
                if (
                    row["source"] not in config["allowed_sources"]
                    or row["desk"] not in config["allowed_desks"]
                ):
                    quarantine.append({**annotated, "reason": "unauthorized_scope"})
                    continue
                if row["currency"] != "BRL" or row["side"] not in {"BUY", "SELL"}:
                    quarantine.append({**annotated, "reason": "invalid_record"})
                    continue
                accepted.append(annotated)

    return accepted, quarantine, rows_read


def calculate_portfolio(accepted: list[dict[str, str]], prices: dict[str, Decimal], config):
    cash = Decimal(str(config["opening_cash_brl"]))
    positions: dict[str, int] = defaultdict(int)

    for row in accepted:
        quantity = int(row["quantity"])
        price = Decimal(row["price"])
        fee = Decimal(row["fee"])
        notional = price * quantity
        if row["side"] == "BUY":
            cash -= notional + fee
            positions[row["symbol"]] += quantity
        else:
            cash += notional - fee
            positions[row["symbol"]] -= quantity

    market_value = sum(Decimal(quantity) * prices[symbol] for symbol, quantity in positions.items())
    gross_exposure = sum(abs(Decimal(quantity) * prices[symbol]) for symbol, quantity in positions.items())
    nav = cash + market_value
    return cash, dict(sorted(positions.items())), gross_exposure, nav


def load_prices(path: Path):
    by_symbol: dict[str, list[tuple[str, Decimal]]] = defaultdict(list)
    with path.open(newline="") as handle:
        for row in csv.DictReader(handle):
            by_symbol[row["symbol"]].append((row["date"], Decimal(row["close"])))
    for rows in by_symbol.values():
        rows.sort()
    return by_symbol


def build_features(by_symbol, cutoff_date: str):
    features: list[dict[str, object]] = []
    for symbol, prices in sorted(by_symbol.items()):
        returns = [
            (prices[index][0], float(prices[index][1] / prices[index - 1][1] - 1))
            for index in range(1, len(prices))
        ]
        for index in range(len(returns) - 1):
            feature_date, feature_return = returns[index]
            target_date, target_return = returns[index + 1]
            features.append(
                {
                    "symbol": symbol,
                    "feature_date": feature_date,
                    "target_date": target_date,
                    "feature_return": feature_return,
                    "target_return": target_return,
                    "split": "train" if target_date <= cutoff_date else "test",
                }
            )
    return features


def fit_model(features):
    training = [row for row in features if row["split"] == "train"]
    mean_x = sum(row["feature_return"] for row in training) / len(training)
    mean_y = sum(row["target_return"] for row in training) / len(training)
    denominator = sum((row["feature_return"] - mean_x) ** 2 for row in training)
    slope = (
        sum(
            (row["feature_return"] - mean_x) * (row["target_return"] - mean_y)
            for row in training
        )
        / denominator
        if denominator
        else 0.0
    )
    intercept = mean_y - slope * mean_x
    for row in features:
        row["prediction"] = intercept + slope * row["feature_return"]
    test = [row for row in features if row["split"] == "test"]
    rmse = math.sqrt(
        sum((row["prediction"] - row["target_return"]) ** 2 for row in test) / len(test)
    )
    return {"intercept": intercept, "slope": slope}, {
        "training_rows": len(training),
        "test_rows": len(test),
        "rmse": rmse,
    }


def run(input_dir: Path, config_path: Path, output_dir: Path) -> None:
    config = json.loads(config_path.read_text())
    output_dir.mkdir(parents=True, exist_ok=True)
    accepted, quarantine, rows_read = ingest_trades(input_dir, config)
    price_history = load_prices(input_dir / "market_prices.csv")
    valuation_prices = {
        symbol: dict(rows)[config["valuation_date"]] for symbol, rows in price_history.items()
    }
    cash, positions, gross_exposure, nav = calculate_portfolio(
        accepted, valuation_prices, config
    )

    features = build_features(price_history, config["model_cutoff_date"])
    model, metrics = fit_model(features)

    summary = {
        "rows_read": rows_read,
        "accepted_rows": len(accepted),
        "duplicate_rows": sum(row["reason"] == "duplicate_event" for row in quarantine),
        "future_rows": sum(row["reason"] == "after_cutoff" for row in quarantine),
        "unauthorized_rows": sum(
            row["reason"] == "unauthorized_scope" for row in quarantine
        ),
        "opening_cash_brl": config["opening_cash_brl"],
        "closing_cash_brl": float(cash),
        "positions": positions,
        "gross_exposure_brl": float(gross_exposure),
        "gross_exposure_limit_brl": config["gross_exposure_limit_brl"],
        "within_exposure_limit": gross_exposure
        <= Decimal(str(config["gross_exposure_limit_brl"])),
        "nav_brl": float(nav),
        "pnl_brl": float(nav - Decimal(str(config["opening_cash_brl"]))),
    }
    lineage_paths = sorted((input_dir / "lotes").glob("*.csv")) + [
        input_dir / "market_prices.csv"
    ]
    lineage = {
        "inputs": [
            {
                "path": str(path.relative_to(input_dir)),
                "sha256": sha256(path),
                "bytes": path.stat().st_size,
            }
            for path in lineage_paths
        ]
    }

    write_json(output_dir / "summary.json", summary)
    write_json(output_dir / "model.json", model)
    write_json(output_dir / "model_metrics.json", metrics)
    write_json(output_dir / "lineage.json", lineage)
    write_csv(
        output_dir / "accepted_trades.csv",
        TRADE_FIELDS + ["source_file"],
        accepted,
    )
    write_csv(
        output_dir / "quarantine.csv",
        TRADE_FIELDS + ["source_file", "reason"],
        quarantine,
    )
    write_csv(
        output_dir / "features.csv",
        [
            "symbol",
            "feature_date",
            "target_date",
            "feature_return",
            "target_return",
            "split",
            "prediction",
        ],
        features,
    )


if __name__ == "__main__":
    arguments = parse_args()
    run(arguments.input, arguments.config, arguments.output)
