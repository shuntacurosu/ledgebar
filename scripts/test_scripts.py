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


class CheckRepo(unittest.TestCase):
    cr = load("check-repo")

    def test_only_windows_11_is_mentioned(self):
        old = "Windows " + "10"
        for line in [f"Runs xbar plugins on {old} and 11.", f"on {old}/11", "badge/Windows-" + "10%20%7C%2011", "Win" + "10"]:
            self.assertTrue(self.cr.mentions_of_old_windows("README.md", line), line)
        self.assertEqual(self.cr.mentions_of_old_windows("README.md", "Runs on Windows 11. Version 10.0.22000."), [])

    def test_readme_size_claims_follow_the_exe(self):
        readme = "One tiny exe, about 400 KB. Or ledgebar.exe (about 400 KB)."
        self.assertEqual(len(self.cr.stale_size_claims(readme, 536_064)), 2)
        self.assertEqual(self.cr.stale_size_claims("about 550 KB", 547_840), [])

    def test_dynamic_crt_imports(self):
        self.assertEqual(len(self.cr.dynamic_crt_imports(b"\0KERNEL32.dll\0VCRUNTIME140.dll\0api-ms-win-crt-heap-l1-1-0.dll\0")), 2)
        self.assertEqual(self.cr.dynamic_crt_imports(b"\0KERNEL32.dll\0USER32.dll\0"), [])


class BumpVersion(unittest.TestCase):
    bump = load("bump-version")

    def test_changes_only_the_package_version(self):
        after = self.bump.set_package_version(CARGO_0_1_1, "0.1.2")
        self.bump.assert_only_version_changed(CARGO_0_1_1, after, "0.1.2")
        self.assertIn('version = "0.101"', after)

    def test_rejects_the_regex_replace_that_broke_the_build(self):
        import re
        broken = re.sub(r'(?m)^version = "0.1.1"', 'version = "0.1.2"', CARGO_0_1_1)
        self.assertNotIn('"0.101"', broken)
        with self.assertRaisesRegex(ValueError, "dependencies"):
            self.bump.assert_only_version_changed(CARGO_0_1_1, broken, "0.1.2")


class PackageManifests(unittest.TestCase):
    pm = load("package-manifests")

    def test_product_code_comes_from_the_installer_app_id(self):
        iss = (HERE.parent / "installer" / "ledgebar.iss").read_text(encoding="utf-8")
        code = self.pm.product_code()
        self.assertTrue(code.endswith("}_is1"))
        self.assertIn("AppId={" + code.removesuffix("_is1"), iss)



class PublishRelease(unittest.TestCase):
    pr = load("publish-release")

    def test_rejects_a_prerelease(self):
        v010 = {"tag_name": "v0.1.0", "prerelease": True, "draft": False}
        errors = self.pr.check_published(v010, latest_tag="(none)")
        self.assertTrue(any("prerelease" in e for e in errors))
        self.assertTrue(any("releases/latest" in e for e in errors))

    def test_accepts_the_latest_full_release(self):
        ok = {"tag_name": "v0.1.2", "prerelease": False, "draft": False}
        self.assertEqual(self.pr.check_published(ok, latest_tag="v0.1.2"), [])

    def test_notes_need_the_code_signing_policy_link_and_xbar_credit(self):
        self.assertEqual(len(self.pr.check_notes("New stuff.")), 2)
        good = "Thanks to xbar. See the [code signing policy](https://github.com/x/y#code-signing-policy)."
        self.assertEqual(self.pr.check_notes(good), [])
        self.assertEqual(len(self.pr.check_notes(good + " Runs on Windows " + "10 too.")), 1)

    def test_finds_a_draft_by_its_tag(self):
        releases = [{"tag_name": "v0.1.2", "draft": False}, {"tag_name": "v9.9.9", "draft": True, "assets": []}]
        self.assertTrue(self.pr.release_with_tag(releases, "v9.9.9")["draft"])
        self.assertTrue(self.pr.check_draft(self.pr.release_with_tag(releases, "v8.0.0")))

    def test_draft_must_carry_all_files(self):
        draft = {"tag_name": "v9.9.9", "draft": True, "assets": [{"name": "ledgebar.exe"}]}
        self.assertEqual(len(self.pr.check_draft(draft)), len(self.pr.ASSETS) - 1)


if __name__ == "__main__":
    unittest.main()
