import contextlib
import io
import json
import unittest
from unittest.mock import patch

import check_capture_apps as checker


class CaptureAppChecks(unittest.TestCase):
    def lock(self, app, sha="a" * 40):
        repo, name = checker.APPS[app]
        ref = "tag=v1.2.3" if name == "teyvatme-core" else f"rev={sha}"
        return (
            f'[[package]]\nname = "{name}"\n'
            f'source = "git+https://github.com/{repo}?{ref}#{sha}"\n'
        )

    def check(self, fetch):
        manifest = {"sources": [
            {"repository": repo, "reviewed_revision": "a" * 40}
            for repo, _ in checker.APPS.values()
        ]}
        output = io.StringIO()
        with (
            patch.object(checker.Path, "read_text", return_value=json.dumps(manifest)),
            patch.object(checker, "load_lock", side_effect=fetch),
            contextlib.redirect_stdout(output),
            contextlib.redirect_stderr(output),
        ):
            status = checker.main()
        return status, output.getvalue()

    def test_rev_and_tag_are_compared_by_resolved_commit(self):
        status, output = self.check(self.lock)
        self.assertEqual(status, 0)
        self.assertEqual(output.count("MATCH "), 2)
        status, output = self.check(lambda app: self.lock(app, "b" * 40))
        self.assertEqual(status, 1)
        self.assertEqual(output.count("REVIEW "), 2)

    def test_one_outage_does_not_hide_drift_in_the_other_app(self):
        def fetch(app):
            if app == "konkers/irminsul":
                raise OSError("offline")
            return self.lock(app, "b" * 40)

        status, output = self.check(fetch)
        self.assertEqual(status, 2)
        self.assertIn("UNVERIFIED konkers/irminsul", output)
        self.assertIn("REVIEW Moongazer-Project/Moongazer", output)

    def test_missing_ambiguous_and_unexpected_sources_are_unverified(self):
        app = "konkers/irminsul"
        lock = self.lock(app)
        for body in ("", "package = []", lock + lock, self.lock(app, "bad"),
                     lock.replace("konkers/", "someone/")):
            with self.subTest(body=body):
                status, output = self.check(lambda _: body)
                self.assertEqual(status, 2)
                self.assertNotIn("MATCH ", output)


if __name__ == "__main__":
    unittest.main()
