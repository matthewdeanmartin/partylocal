"""The physical board(s) this app runs on, for miniframework's boardsafe.
Replacing a board is a deliberate edit to `mac`.
"""
from pathlib import Path

from boardsafe.boards import Board

ROOT = Path(__file__).resolve().parent

BOARDS = {
    's3': Board(
        id='s3', name='ESP32-S3 N16R8 (party)', app='party', chip='esp32s3',
        target='xtensa-esp32s3-espidf', flash_size='16MB', bootloader_offset=0x0,
        hostname='party.local', mac='ac:a7:04:2c:29:9c', target_dir='C:/tmp/pts3',
        binary='party-s3', partitions='partitions.csv',
        web_dir='.embuild/web', root=ROOT, cert='party', ca='certs/household-ca.crt'),
}
