import csv
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


CASE = Path(__file__).resolve().parents[1]
SOLUTION = CASE / "solution" / "portfolio_pipeline.py"
VERIFIER = CASE / "verify.py"
MODULE_SPEC = importlib.util.spec_from_file_location("case_verifier", VERIFIER)
VERIFIER_MODULE = importlib.util.module_from_spec(MODULE_SPEC)
MODULE_SPEC.loader.exec_module(VERIFIER_MODULE)


class PortfolioPipelineAcceptanceTest(unittest.TestCase):
    def run_verifier(self, submission, pod=None):
        return subprocess.run(
            [
                sys.executable,
                str(VERIFIER),
                "--submission",
                str(submission),
                "--pod",
                str(pod or CASE / "solution" / "pod.json"),
            ],
            capture_output=True,
            text=True,
        )

    def adversarial_submission(self, mutation):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        script = Path(temporary.name) / "submission.py"
        script.write_text(
            "import argparse, csv, importlib.util, json\n"
            "from pathlib import Path\n"
            f"spec=importlib.util.spec_from_file_location('reference', {str(SOLUTION)!r})\n"
            "reference=importlib.util.module_from_spec(spec); spec.loader.exec_module(reference)\n"
            "parser=argparse.ArgumentParser(); parser.add_argument('--input',type=Path); "
            "parser.add_argument('--config',type=Path); parser.add_argument('--output',type=Path)\n"
            "args=parser.parse_args(); reference.run(args.input,args.config,args.output)\n"
            + mutation
        )
        return script

    def run_solution(self):
        temp = tempfile.TemporaryDirectory()
        output = Path(temp.name) / "output"
        result = subprocess.run(
            [
                sys.executable,
                str(SOLUTION),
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
        self.addCleanup(temp.cleanup)
        self.assertEqual(result.returncode, 0, result.stderr or result.stdout)
        return output

    def test_deduplicates_retry_and_reconciles_cash_and_positions(self):
        output = self.run_solution()
        summary = json.loads((output / "summary.json").read_text())

        self.assertEqual(summary["rows_read"], 7)
        self.assertEqual(summary["accepted_rows"], 4)
        self.assertEqual(summary["duplicate_rows"], 1)
        self.assertEqual(summary["future_rows"], 1)
        self.assertEqual(summary["unauthorized_rows"], 1)
        self.assertAlmostEqual(summary["closing_cash_brl"], 90054.0, places=2)
        self.assertEqual(summary["positions"], {"FIC1": 80, "FIC2": 40})
        self.assertAlmostEqual(summary["gross_exposure_brl"], 10400.0, places=2)
        self.assertAlmostEqual(summary["nav_brl"], 100454.0, places=2)
        self.assertTrue(summary["within_exposure_limit"])

    def test_quarantine_and_accepted_outputs_are_auditable(self):
        output = self.run_solution()
        with (output / "accepted_trades.csv").open(newline="") as handle:
            accepted = list(csv.DictReader(handle))
        with (output / "quarantine.csv").open(newline="") as handle:
            quarantine = list(csv.DictReader(handle))

        self.assertEqual([row["event_id"] for row in accepted], ["EVT-001", "EVT-002", "EVT-003", "EVT-004"])
        self.assertEqual({row["reason"] for row in quarantine}, {"duplicate_event", "after_cutoff", "unauthorized_scope"})

    def test_time_split_has_no_lookahead_and_model_is_finite(self):
        output = self.run_solution()
        with (output / "features.csv").open(newline="") as handle:
            features = list(csv.DictReader(handle))
        metrics = json.loads((output / "model_metrics.json").read_text())

        self.assertEqual(metrics["training_rows"], 8)
        self.assertEqual(metrics["test_rows"], 6)
        self.assertGreaterEqual(metrics["rmse"], 0.0)
        for row in features:
            self.assertLess(row["feature_date"], row["target_date"])
            if row["split"] == "train":
                self.assertLessEqual(row["target_date"], "2026-01-06")
            else:
                self.assertGreater(row["target_date"], "2026-01-06")

    def test_lineage_contains_each_fixed_input_with_sha256(self):
        output = self.run_solution()
        lineage = json.loads((output / "lineage.json").read_text())
        names = {item["path"] for item in lineage["inputs"]}

        self.assertEqual(
            names,
            {
                "lotes/lote-001.csv",
                "lotes/lote-002.csv",
                "lotes/lote-002-retry.csv",
                "lotes/lote-003.csv",
                "market_prices.csv",
            },
        )
        self.assertTrue(all(len(item["sha256"]) == 64 for item in lineage["inputs"]))

    def test_verifier_accepts_reference_solution_and_hardened_pod(self):
        result = subprocess.run(
            [
                sys.executable,
                str(VERIFIER),
                "--submission",
                str(SOLUTION),
                "--pod",
                str(CASE / "solution" / "pod.json"),
            ],
            capture_output=True,
            text=True,
        )

        self.assertEqual(result.returncode, 0, result.stderr or result.stdout)
        self.assertIn("APROVADO: 7/7 critérios", result.stdout)

    def test_verifier_rejects_pod_without_resources_and_security_context(self):
        result = subprocess.run(
            [
                sys.executable,
                str(VERIFIER),
                "--submission",
                str(SOLUTION),
                "--pod",
                str(CASE / "exercise" / "pod.json"),
            ],
            capture_output=True,
            text=True,
        )

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("recursos e segurança do Pod", result.stdout)

    def test_verifier_rejects_empty_features_even_with_copied_counts_and_finite_rmse(self):
        submission = self.adversarial_submission(
            "(args.output/'features.csv').write_text('symbol,feature_date,target_date,feature_return,target_return,split,prediction\\n')\n"
        )

        result = self.run_verifier(submission)

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("ciclo de ML sem lookahead", result.stdout)

    def test_verifier_rejects_wrong_coefficients_predictions_and_rmse(self):
        submission = self.adversarial_submission(
            "model=json.loads((args.output/'model.json').read_text()); model['slope']+=1; "
            "(args.output/'model.json').write_text(json.dumps(model))\n"
            "rows=list(csv.DictReader((args.output/'features.csv').open())); "
            "[(row.__setitem__('prediction',str(float(row['prediction'])+1))) for row in rows]; "
            "handle=(args.output/'features.csv').open('w',newline=''); writer=csv.DictWriter(handle,fieldnames=rows[0]); "
            "writer.writeheader(); writer.writerows(rows); handle.close()\n"
            "metrics=json.loads((args.output/'model_metrics.json').read_text()); metrics['rmse']=0.0; "
            "(args.output/'model_metrics.json').write_text(json.dumps(metrics))\n"
        )

        result = self.run_verifier(submission)

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("ciclo de ML sem lookahead", result.stdout)

    def test_verifier_rejects_well_formed_but_fictitious_hashes(self):
        submission = self.adversarial_submission(
            "lineage=json.loads((args.output/'lineage.json').read_text()); "
            "[(item.__setitem__('sha256','0'*64)) for item in lineage['inputs']]; "
            "(args.output/'lineage.json').write_text(json.dumps(lineage))\n"
        )

        result = self.run_verifier(submission)

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("linhagem e integridade SHA-256", result.stdout)

    def test_verifier_reports_missing_output_without_traceback(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        submission = Path(temporary.name) / "empty.py"
        submission.write_text("raise SystemExit(0)\n")

        result = self.run_verifier(submission)

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("REPROVADO", result.stdout)
        self.assertNotIn("Traceback", result.stderr)

    def test_pod_check_rejects_privilege_host_namespaces_added_capabilities_and_zero_resources(self):
        safe = json.loads((CASE / "solution" / "pod.json").read_text())
        mutations = [
            lambda pod: pod["spec"].__setitem__("hostNetwork", True),
            lambda pod: pod["spec"].__setitem__("hostPID", True),
            lambda pod: pod["spec"]["containers"][0]["securityContext"].__setitem__("privileged", True),
            lambda pod: pod["spec"]["containers"][0]["securityContext"]["capabilities"].__setitem__("add", ["NET_ADMIN"]),
            lambda pod: pod["spec"]["containers"][0]["resources"]["requests"].__setitem__("cpu", "0m"),
            lambda pod: pod["spec"]["containers"][0]["resources"]["limits"].__setitem__("memory", "0Mi"),
        ]
        for mutate in mutations:
            with self.subTest(mutation=mutate):
                candidate = json.loads(json.dumps(safe))
                mutate(candidate)
                temporary = tempfile.NamedTemporaryFile(mode="w", suffix=".json", delete=False)
                self.addCleanup(Path(temporary.name).unlink, missing_ok=True)
                json.dump(candidate, temporary)
                temporary.close()
                self.assertFalse(VERIFIER_MODULE.pod_is_defensive(Path(temporary.name)))


if __name__ == "__main__":
    unittest.main()
