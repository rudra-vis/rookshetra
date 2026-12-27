# Sources of `docs/how-the-engine-works.html`

Rebuild the page after changing `body.html`, `page.js` or `style.css`:

    python3 build.py

Check it (page numbers against the app's own, both browsers, all widths):

    node check.mjs chromium
    node check.mjs webkit

When the engine or its weights change, make the numbers again first:

    cd dump && cargo build --release --target-dir ../../../target/explain && cd ..
    ../../target/explain/release/dump < p3.tsv > final.json
    python3 data.py && python3 build.py

`dump/src/habits/` is a copy of `crates/coach-core/src/human2/habits*` that also lists the parts of a score.
It stops with an error when its sum differs from the app's, so copy the files again if that happens.
Numbers written in the text (`body.html`) come from `docs/evidence/` and must be changed by hand.
