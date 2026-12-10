"""Regression for feature-selected Windows SBOM edges; no executable/VM operations."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
from windows_release_inventory import selected_cargo_edges


class SelectedGraphTests(unittest.TestCase):
    def setUp(self):
        self.packages = {
            'gui': {'name': 'gui', 'version': '0.1.0'},
            'server': {'name': 'server', 'version': '0.1.0'},
            'serde': {'name': 'serde', 'version': '1.0.0'},
            'core': {'name': 'core', 'version': '1.0.0'},
            'optional': {'name': 'chrono', 'version': '0.4.45'},
        }

    def test_optional_metadata_entry_is_not_a_selected_dependency(self):
        tree = '0gui v0.1.0 (D:\\月见 source)\n1serde v1.0.0\n2core v1.0.0\n\n0server v0.1.0\n1serde v1.0.0 (*)\n'
        edges = selected_cargo_edges(tree, self.packages, ['gui', 'server'])
        self.assertNotIn('optional', edges)
        self.assertEqual(edges['gui'], {'serde'})
        self.assertEqual(edges['server'], {'serde'})
        self.assertEqual(edges['serde'], {'core'})

    def test_ambiguous_sources_missing_root_and_bad_depth_fail_closed(self):
        ambiguous = {**self.packages, 'other-source': self.packages['serde']}
        for text, packages, roots in [
            ('0gui v0.1.0\n1serde v1.0.0', ambiguous, ['gui']),
            ('0gui v0.1.0', self.packages, ['gui', 'server']),
            ('0gui v0.1.0\n2serde v1.0.0', self.packages, ['gui']),
        ]:
            with self.subTest(text=text, roots=roots), self.assertRaises(ValueError):
                selected_cargo_edges(text, packages, roots)


if __name__ == '__main__':
    unittest.main()
