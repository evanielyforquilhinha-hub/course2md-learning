"""Publisher mistakes, not certificates: bind a received native pair to a source archive."""
import json
from pathlib import Path
import unittest

import build_portable as builder
import test_builder_publication as fixture


class NativeReceiptGateTests(unittest.TestCase):
    hash = staticmethod(fixture.BuilderPublicationTests.hash)
    put = staticmethod(fixture.BuilderPublicationTests.put)
    compiler = fixture.BuilderPublicationTests.compiler

    def setUp(self):
        fixture.BuilderPublicationTests.setUp(self)
        self.bundle=self.stage/'source.zip'
        self.receipt=self.stage/'native-build-receipt.json'
        self.put(self.bundle,b'pinned source fixture rev A')
        self.args.release_source_bundle=self.bundle
        self.args.native_build_receipt=self.receipt
        self.record={'schema':'course-native-build-receipt/v1','target':'x86_64-pc-windows-msvc',
              'source_bundle_sha256':self.hash(self.bundle),
              'artifacts':{name:self.hash(self.args.native/name)
                           for name in ('course2md.exe','course2md-desktop.exe')}}
        self.pin_receipt()

    def pin_receipt(self):
        self.put(self.receipt,json.dumps(self.record).encode('utf8'))
        self.args.expected_receipt_sha256=self.hash(self.receipt)

    def expect_block(self,phrase):
        with self.assertRaisesRegex(ValueError,phrase):
            builder.build(self.args)
        self.assertEqual(list(self.dest.iterdir()),[])
        self.csc.assert_not_called()

    def test_frozen_receipt_matching_source_and_staged_pair_is_accepted(self):
        builder.build(self.args)
        self.assertTrue(self.args.out.is_file())
        self.assertTrue(self.stamp.is_file())

    def test_same_named_but_new_source_bundle_cannot_cover_old_engine_pair(self):
        self.put(self.bundle,b'new source fixture rev B; identical filename')
        self.expect_block('源码')

    def test_stale_desktop_while_cli_matches_cannot_pass_as_new_pair(self):
        self.put(self.args.native/'course2md-desktop.exe',b'older desktop bytes')
        self.expect_block('course2md-desktop.exe')

    def test_stale_cli_while_desktop_matches_cannot_pass_as_new_pair(self):
        self.put(self.args.native/'course2md.exe',b'older CLI bytes')
        self.expect_block('course2md.exe')

    def test_locally_edited_receipt_with_old_artifact_must_not_match_runner_pin(self):
        self.put(self.args.native/'course2md.exe',b'older CLI bytes')
        self.record['artifacts']['course2md.exe']=self.hash(self.args.native/'course2md.exe')
        self.put(self.receipt,json.dumps(self.record).encode('utf8'))
        self.expect_block('构建记录.*SHA-256')

    def test_proof_with_an_argument_missing_does_not_fall_back_to_private_qa(self):
        self.args.release_source_bundle=None
        self.expect_block('三个')

    def test_matching_receipt_still_blocks_embedded_local_paths(self):
        for name, path, codec in [
            ('course2md.exe', r'C:\Users\tester\project\main.rs', 'utf-16le'),
            ('course2md-desktop.exe', r'E:\旧工程\course2md-custom\desktop\lib.rs', 'utf8'),
            ('course2md-desktop.exe', 'D:/.cargo/registry/src/lib.rs', 'utf8'),
        ]:
            with self.subTest(path=path):
                exe = self.args.native / name
                original = exe.read_bytes()
                self.put(exe, b'x' * (1024 * 1024 - 3) + path.encode(codec))
                self.record['artifacts'][name] = self.hash(exe)
                self.pin_receipt()
                self.expect_block('本机构建路径')
                self.put(exe, original)
                self.record['artifacts'][name] = self.hash(exe)

    def test_project_url_is_not_a_windows_path(self):
        from native_receipt import check_build_paths
        exe = self.args.native / 'course2md.exe'
        for codec in ('utf8', 'utf-16le'):
            self.put(exe, 'https://github.com/example/course2md-learning/releases'.encode(codec))
            check_build_paths(exe)

    def test_pinned_receipt_must_identify_windows_x64_msvc(self):
        self.record['target']='aarch64-pc-windows-msvc'
        self.pin_receipt()
        self.expect_block('x86_64-pc-windows-msvc')


if __name__=='__main__':
    unittest.main(verbosity=2)
