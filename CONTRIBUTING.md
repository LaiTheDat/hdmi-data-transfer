# Contributing

Bug reports and pull requests are welcome in English or Vietnamese.

## Reporting a problem

Open a [hardware report](https://github.com/nguyenvancaokyfpt/hdmi-data-transfer/issues/new?template=hardware.yml). The PC app
collects the technical details for you under **Settings → Copy details**. Reports that a graphics card works are welcome too:
they turn a beta row of the [compatibility table](README.md#compatibility) into a tested one.

## Supporting another graphics card

File transfer needs nothing special. Claude Code over HDMI needs a way to read 64 bytes at a time from I2C address `0xA0` on the
port the capture card uses, without administrator rights and without the driver answering from a cache.

Each vendor has one file in `apps/desktop/src/claude/ddc/`. Write an `open` function like those in `intel.rs` and `amd.rs`, add
it to `DRIVERS` in `mod.rs`, and add a test with stand-in driver functions so the code runs in CI, where no such card exists.

## Making a change

1. See [Building](README.md#building) for the tools you need.
2. Run the tests: `cargo test -p hdmi-data-core -p hdmi-data-link -p hdmi-data-receiver -p hdmi-data`.
3. Write code, comments and commit messages in English. Start commit subjects with a verb, such as "Fix reconnecting after an unplug".
4. Changes to the frame format or the two-way link must be made on both sides, since the two apps have to understand each other.

Never write to the capture card's flash memory. Registers in RAM are enough and reset when the card is unplugged.

## Translations

English is the source language.

| Where | English | Vietnamese |
|---|---|---|
| PC app | Text inside `tr("…")` and `tr!("…")` | `apps/desktop/src/i18n/vi.rs` |
| Android app | `apps/android/app/src/main/res/values/strings.xml` | `apps/android/app/src/main/res/values-vi/strings.xml` |
| README | `README.md` | `README.vi.md` |
| User guide | `docs/user-guide.html` | `docs/user-guide.vi.html` |

A test fails if a text in the PC app has no Vietnamese translation.
