"""Regenerate src/stix-symbols.woff2: run `python3 scripts/subset-stix.py` in web/.

Install the locked npm dependencies first. Regeneration uses FontTools and Brotli
(4.69.1 and 1.2.1 respectively); the site build uses the checked-in output.
The font remains under the SIL Open Font License, Version 1.1:
see public/licenses/stix-two-math-LICENSE.txt.
"""

from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

WEB = Path(__file__).resolve().parents[1]
SOURCE = WEB / "node_modules/@fontsource/stix-two-math/files/stix-two-math-latin-400-normal.woff2"
OUTPUT = WEB / "src/stix-symbols.woff2"


def main():
    options = subset.Options()
    options.hinting = True
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    options.recalc_timestamp = False
    subsetter = subset.Subsetter(options=options)
    subsetter.populate(text="→↗▾◐⚠")
    with TTFont(SOURCE, recalcTimestamp=options.recalc_timestamp) as font:
        subsetter.subset(font)
        font.save(OUTPUT)


if __name__ == "__main__":
    main()
