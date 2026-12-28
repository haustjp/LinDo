import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import render_download_matrix as rdm


class RenderDownloadMatrixPortableTest(unittest.TestCase):
    def test_resolves_windows_portable_zips_without_breaking_macos_links(self):
        assets = [
            "lindo-1.1.75-build224.apk",
            "Lindo-1.1.75-windows-x64-setup.exe",
            "Lindo-1.1.75-windows-x64.msi",
            "Lindo-1.1.75-windows-x64-portable.zip",
            "Lindo-1.1.75-windows-arm64-setup.exe",
            "Lindo-1.1.75-windows-arm64.msi",
            "Lindo-1.1.75-windows-arm64-portable.zip",
            "Lindo-1.1.75-macos-arm64.dmg",
            "Lindo-1.1.75-macos-x64.dmg",
            "Lindo-1.1.75-macos-x64.zip",
        ]
        urls = rdm.resolve_asset_urls("lucaslus/LinDo", "v1.1.75", assets, strict_existing=True)
        self.assertTrue(urls["win_portable"].endswith("Lindo-1.1.75-windows-x64-portable.zip"))
        self.assertTrue(urls["win_portable_arm64"].endswith("Lindo-1.1.75-windows-arm64-portable.zip"))
        self.assertTrue(urls["mac_x64"].endswith("Lindo-1.1.75-macos-x64.dmg"))
        table = rdm.render_os_table(urls, badges=True)
        self.assertIn("便携免安装 ZIP · x64", table)
        self.assertIn("便携免安装 ZIP · arm64", table)

    def test_omits_portable_links_when_release_has_no_portable_zip(self):
        assets = [
            "Lindo-1.1.74-windows-x64-setup.exe",
            "Lindo-1.1.74-windows-x64.msi",
        ]
        urls = rdm.resolve_asset_urls("lucaslus/LinDo", "v1.1.74", assets, strict_existing=True)
        self.assertEqual(urls["win_portable"], "")
        self.assertEqual(urls["win_portable_arm64"], "")
        table = rdm.render_os_table(urls, badges=False)
        self.assertNotIn("便携免安装", table)

    def test_merges_cloud_extra_assets_meta_with_local_macos_dir_into_manifest_and_sha256sums(self):
        script = pathlib.Path(__file__).resolve().parent / "render_download_matrix.py"
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            mac_dir = root / "macos"
            mac_dir.mkdir()
            (mac_dir / "Lindo-1.2.0-beta.7-macos-arm64.dmg").write_bytes(b"arm64-dmg")
            (mac_dir / "Lindo-1.2.0-beta.7-macos-x64.dmg").write_bytes(b"x64-dmg")
            meta_file = root / "cloud-assets-meta.json"
            meta_file.write_text(
                json.dumps(
                    [
                        {"name": "lindo-1.2.0-beta.7-build254.apk", "size": 1234, "sha256": "a" * 64},
                        {"name": "Lindo-1.2.0-beta.7-windows-x64-setup.exe", "size": 5678, "sha256": "b" * 64},
                    ]
                ),
                encoding="utf-8",
            )
            notes_out = root / "notes.md"
            latest_out = root / "latest.json"
            upd_out = root / "update-manifest.json"
            sums_out = root / "SHA256SUMS.txt"

            subprocess.run(
                [
                    sys.executable,
                    str(script),
                    "--mode",
                    "release",
                    "--repo",
                    "lucaslus/LinDo",
                    "--tag",
                    "v1.2.0-beta.7",
                    "--assets-dir",
                    str(mac_dir),
                    "--extra-assets-meta",
                    str(meta_file),
                    "--notes-out",
                    str(notes_out),
                    "--manifest-out",
                    str(latest_out),
                    "--update-manifest-out",
                    str(upd_out),
                    "--sha256sums-out",
                    str(sums_out),
                ],
                check=True,
            )

            latest = json.loads(latest_out.read_text(encoding="utf-8"))
            self.assertEqual(latest["android"]["versionCode"], 254)
            upd = json.loads(upd_out.read_text(encoding="utf-8"))
            names = [a["name"] for a in upd["assets"]]
            self.assertEqual(
                names,
                [
                    "Lindo-1.2.0-beta.7-macos-arm64.dmg",
                    "Lindo-1.2.0-beta.7-macos-x64.dmg",
                    "Lindo-1.2.0-beta.7-windows-x64-setup.exe",
                    "lindo-1.2.0-beta.7-build254.apk",
                ],
            )
            sums = sums_out.read_text(encoding="utf-8")
            self.assertIn(("a" * 64) + "  lindo-1.2.0-beta.7-build254.apk", sums)
            self.assertIn("latest.json", sums)
            self.assertIn("update-manifest.json", sums)


if __name__ == "__main__":
    unittest.main()
