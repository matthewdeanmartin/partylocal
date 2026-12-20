"""Deployment transport guards run before opening the serial port."""
import unittest
from manifest import require_transport


class TransportTests(unittest.TestCase):
    def test_plain_image_cannot_be_deployed_as_https(self):
        with self.assertRaisesRegex(ValueError, 'Image transport is http, requested https'):
            require_transport({'features': 'esp32,bundled-web'}, 'https')

    def test_explicit_transport_matches_built_image(self):
        for features, expected in [('esp32', 'http'), ('esp32,https', 'https'), ('esp32,http2', 'http2')]:
            with self.subTest(features=features):
                require_transport({'features': features}, expected)

    def test_unknown_manifest_and_http2_downgrade_are_rejected(self):
        with self.assertRaisesRegex(ValueError, 'no transport evidence'):
            require_transport({}, 'https')
        with self.assertRaisesRegex(ValueError, 'requested http2'):
            require_transport({'features': 'esp32,https'}, 'http2')


if __name__ == '__main__':
    unittest.main()
