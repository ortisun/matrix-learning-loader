#!/usr/bin/env python3
"""Executa uma submissão local e verifica sete resultados observáveis."""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import math
import re
import subprocess
import sys
import tempfile
from pathlib import Path


CASE = Path(__file__).resolve().parent
EXPECTED_INPUTS = {
    "lotes/lote-001.csv",
    "lotes/lote-002.csv",
    "lotes/lote-002-retry.csv",
    "lotes/lote-003.csv",
    "market_prices.csv",
}


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--submission", type=Path, required=True)
    parser.add_argument("--pod", type=Path, required=True)
    return parser.parse_args()


def read_csv(path: Path) -> list[dict[str, str]]:
    with path.open(newline="") as handle:
        return list(csv.DictReader(handle))


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def expected_lineage() -> dict[str, tuple[str, int]]:
    return {
        relative: (
            file_sha256(CASE / "data" / relative),
            (CASE / "data" / relative).stat().st_size,
        )
        for relative in EXPECTED_INPUTS
    }


def expected_ml():
    prices: dict[str, list[tuple[str, float]]] = {}
    for row in read_csv(CASE / "data" / "market_prices.csv"):
        prices.setdefault(row["symbol"], []).append((row["date"], float(row["close"])))

    features = []
    for symbol, observations in sorted(prices.items()):
        observations.sort()
        returns = [
            (observations[index][0], observations[index][1] / observations[index - 1][1] - 1)
            for index in range(1, len(observations))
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
                    "split": "train" if target_date <= "2026-01-06" else "test",
                }
            )

    training = [row for row in features if row["split"] == "train"]
    mean_x = sum(row["feature_return"] for row in training) / len(training)
    mean_y = sum(row["target_return"] for row in training) / len(training)
    denominator = sum((row["feature_return"] - mean_x) ** 2 for row in training)
    slope = sum(
        (row["feature_return"] - mean_x) * (row["target_return"] - mean_y)
        for row in training
    ) / denominator
    intercept = mean_y - slope * mean_x
    for row in features:
        row["prediction"] = intercept + slope * row["feature_return"]
    test = [row for row in features if row["split"] == "test"]
    rmse = math.sqrt(
        sum((row["prediction"] - row["target_return"]) ** 2 for row in test) / len(test)
    )
    return features, {"intercept": intercept, "slope": slope}, rmse


def ml_output_matches(features, model, metrics) -> bool:
    expected_features, expected_model, expected_rmse = expected_ml()
    if len(features) != len(expected_features):
        return False
    keys = ("symbol", "feature_date", "target_date")
    candidate = {tuple(row[name] for name in keys): row for row in features}
    if len(candidate) != len(features):
        return False
    for expected in expected_features:
        row = candidate.get(tuple(expected[name] for name in keys))
        if row is None or row.get("split") != expected["split"]:
            return False
        for name in ("feature_return", "target_return", "prediction"):
            try:
                actual = float(row[name])
            except (KeyError, TypeError, ValueError):
                return False
            if not math.isclose(actual, expected[name], rel_tol=1e-10, abs_tol=1e-12):
                return False
    try:
        coefficients_match = all(
            math.isclose(
                float(model[name]), expected_model[name], rel_tol=1e-10, abs_tol=1e-12
            )
            for name in ("intercept", "slope")
        )
        return (
            coefficients_match
            and metrics.get("training_rows") == sum(
                row["split"] == "train" for row in expected_features
            )
            and metrics.get("test_rows") == sum(
                row["split"] == "test" for row in expected_features
            )
            and math.isclose(
                float(metrics["rmse"]), expected_rmse, rel_tol=1e-10, abs_tol=1e-12
            )
        )
    except (KeyError, TypeError, ValueError):
        return False


def lineage_matches(inputs) -> bool:
    expected = expected_lineage()
    if not isinstance(inputs, list) or len(inputs) != len(expected):
        return False
    candidate = {item.get("path"): item for item in inputs if isinstance(item, dict)}
    if set(candidate) != set(expected):
        return False
    return all(
        item.get("sha256") == expected[path][0]
        and item.get("bytes") == expected[path][1]
        for path, item in candidate.items()
    )


def positive_resource(value) -> bool:
    match = re.fullmatch(r"([0-9]+(?:\.[0-9]+)?)([A-Za-z]+)?", str(value or ""))
    return bool(match and float(match.group(1)) > 0)


def pod_is_defensive(path: Path) -> bool:
    pod = json.loads(path.read_text())
    spec = pod.get("spec", {})
    pod_security = spec.get("securityContext", {})
    containers = spec.get("containers", [])
    if pod.get("kind") != "Pod" or len(containers) != 1:
        return False
    container = containers[0]
    resources = container.get("resources", {})
    requests = resources.get("requests", {})
    limits = resources.get("limits", {})
    security = container.get("securityContext", {})
    secret_names = {"AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN"}
    env_names = {item.get("name") for item in container.get("env", [])}
    return all(
        [
            spec.get("automountServiceAccountToken") is False,
            spec.get("hostNetwork") is not True,
            spec.get("hostPID") is not True,
            spec.get("hostIPC") is not True,
            pod_security.get("runAsNonRoot") is True,
            pod_security.get("seccompProfile", {}).get("type") == "RuntimeDefault",
            all(positive_resource(requests.get(name)) for name in ("cpu", "memory")),
            all(positive_resource(limits.get(name)) for name in ("cpu", "memory")),
            security.get("privileged") is not True,
            security.get("allowPrivilegeEscalation") is False,
            security.get("readOnlyRootFilesystem") is True,
            "ALL" in security.get("capabilities", {}).get("drop", []),
            not security.get("capabilities", {}).get("add", []),
            not (env_names & secret_names),
        ]
    )


def verify(submission: Path, pod: Path) -> int:
    with tempfile.TemporaryDirectory() as temporary:
        output = Path(temporary) / "output"
        process = subprocess.run(
            [
                sys.executable,
                str(submission),
                "--input",
                str(CASE / "data"),
                "--config",
                str(CASE / "config.json"),
                "--output",
                str(output),
            ],
            capture_output=True,
            text=True,
        )
        if process.returncode:
            print("[FALHA] execução local da submissão")
            print(process.stderr or process.stdout)
            return 1

        required = {
            "summary.json",
            "accepted_trades.csv",
            "quarantine.csv",
            "features.csv",
            "model.json",
            "model_metrics.json",
            "lineage.json",
        }
        checks: list[tuple[str, bool]] = []
        available = {path.name for path in output.iterdir()} if output.is_dir() else set()
        checks.append(("arquivos do contrato", required <= available))
        try:
            summary = json.loads((output / "summary.json").read_text())
            accepted = read_csv(output / "accepted_trades.csv")
            quarantine = read_csv(output / "quarantine.csv")
            features = read_csv(output / "features.csv")
            model = json.loads((output / "model.json").read_text())
            metrics = json.loads((output / "model_metrics.json").read_text())
            lineage = json.loads((output / "lineage.json").read_text())

            checks.append(
                (
                    "idempotência, autorização e corte temporal",
                    summary.get("rows_read") == 7
                    and summary.get("accepted_rows") == 4
                    and summary.get("duplicate_rows") == 1
                    and summary.get("future_rows") == 1
                    and summary.get("unauthorized_rows") == 1
                    and [row["event_id"] for row in accepted]
                    == ["EVT-001", "EVT-002", "EVT-003", "EVT-004"]
                    and {row["reason"] for row in quarantine}
                    == {"duplicate_event", "after_cutoff", "unauthorized_scope"},
                )
            )
            checks.append(
                (
                    "reconciliação de caixa, posições e NAV",
                    math.isclose(summary.get("closing_cash_brl", -1), 90054.0, abs_tol=0.01)
                    and summary.get("positions") == {"FIC1": 80, "FIC2": 40}
                    and math.isclose(summary.get("nav_brl", -1), 100454.0, abs_tol=0.01),
                )
            )
            checks.append(
                (
                    "limite de exposição financeira",
                    math.isclose(summary.get("gross_exposure_brl", -1), 10400.0, abs_tol=0.01)
                    and summary.get("within_exposure_limit") is True,
                )
            )
            checks.append(
                (
                    "ciclo de ML sem lookahead",
                    ml_output_matches(features, model, metrics),
                )
            )
            checks.append(
                (
                    "linhagem e integridade SHA-256",
                    lineage_matches(lineage.get("inputs", [])),
                )
            )
        except (OSError, KeyError, TypeError, ValueError, json.JSONDecodeError):
            while len(checks) < 6:
                checks.append(("saída estruturada do pipeline", False))

        try:
            pod_ok = pod_is_defensive(pod)
        except (FileNotFoundError, TypeError, ValueError, json.JSONDecodeError):
            pod_ok = False
        checks.append(("recursos e segurança do Pod", pod_ok))

        for label, passed in checks:
            print(f"[{'OK' if passed else 'FALHA'}] {label}")
        passed_count = sum(passed for _, passed in checks)
        if passed_count == 7:
            print("APROVADO: 7/7 critérios")
            return 0
        print(f"REPROVADO: {passed_count}/7 critérios")
        return 1


if __name__ == "__main__":
    arguments = parse_args()
    raise SystemExit(verify(arguments.submission, arguments.pod))
