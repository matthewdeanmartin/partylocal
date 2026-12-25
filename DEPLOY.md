# Install party on its board

One board: an ESP32-S3 N16R8, MAC `ac:a7:04:2c:29:9c`, at `party.local` (192.168.1.161 when last
seen). People, events and RSVPs are in its `partydata` partition and survive every update. The
household's other N16R8 boards run different apps.

[The board guide](../microcontroller/miniframework/docs/BOARDS.md) explains the commands. What was
installed before is in [DEPLOY_LOG.md](DEPLOY_LOG.md).

## Update

In Git Bash, in the repo's root:

```sh
make check                    # the same gate as GitHub
make firmware                 # HTTPS; TRANSPORT=http or http2 for the others
make image-check
make update PORT=COM11
make probe ADDRESS=192.168.1.161
```

`make undo PORT=COM11` puts the previous firmware back.

**This board may not start by itself afterwards.** If only the red power light is on, press its RESET
button. When it runs, the light blinks "party time" in Morse. Do not open its serial port to check on
it: that puts it in download mode. Read `/api/v1/log.txt` and `/api/v1/sys` instead.

Wi-Fi comes from `.env` (`PARTY_WIFI_SSID` or `WIFI_SSID`, and the password).

## First install

```sh
make flash PORT=COMn MAC=xx:xx:xx:xx:xx:xx
```

Then, straight away, open `http://party.local/` and claim the admin account.
The first visitor becomes admin. Optionally build with `PARTY_SETUP_CODE` to
gate that.

This erases the whole board. It is for a new board only; record it in `api/boards.py` first.

## The hardware measurements

With a `GATE=1` build on the board (the endpoints are open, which is why it is
never a release):

```sh
curl -X POST 'http://party.local/api/v1/gate/storage?records=20000&bytes=200'
curl -X POST 'http://party.local/api/v1/gate/crypto?bytes=262144'
curl -X POST 'http://party.local/api/v1/gate/outbound?secs=300'   # while a bench loads the server
curl 'http://party.local/api/v1/gate'                             # results
curl 'http://party.local/api/v1/sys?fmt=json'                     # heap, largest free block
```

Record the results in [spec/measurements/s3-gate.md](spec/measurements/s3-gate.md).
