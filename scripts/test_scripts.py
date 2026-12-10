"""Tests for the release scripts. Run: python -m unittest discover -s scripts -p "test_*.py" """

import importlib.util
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load(name: str):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), HERE / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


CARGO_0_1_1 = '''[package]
name = "ledgebar"
version = "0.1.1"

[dependencies.windows]
version = "0.101"
'''


class BumpVersion(unittest.TestCase):
    bump = load("bump-version")

    def test_changes_only_the_package_version(self):
        after = self.bump.set_package_version(CARGO_0_1_1, "0.1.2")
        self.bump.verify(CARGO_0_1_1, after, "0.1.2")
        self.assertIn('version = "0.101"', after)

    def test_rejects_the_regex_replace_that_broke_the_build(self):
        # 実際に打ったコマンドと同じ置換。"0.1.1" の . が任意文字に一致し、windows の "0.101" も書き換わった
        import re
        broken = re.sub(r'(?m)^version = "0.1.1"', 'version = "0.1.2"', CARGO_0_1_1)
        self.assertNotIn('"0.101"', broken)
        with self.assertRaisesRegex(ValueError, "dependencies"):
            self.bump.verify(CARGO_0_1_1, broken, "0.1.2")


class PackageManifests(unittest.TestCase):
    pm = load("package-manifests")

    def test_product_code_comes_from_the_installer_app_id(self):
        iss = (HERE.parent / "installer" / "ledgebar.iss").read_text(encoding="utf-8")
        code = self.pm.product_code()
        self.assertTrue(code.endswith("}_is1"))
        self.assertIn("AppId={" + code.removesuffix("_is1"), iss)


if __name__ == "__main__":
    unittest.main()
