# Smaller downloads for redextape

Keep the same editing, compilation, stepping, layout, appearance and loading behaviour. Measure the default page with an empty browser cache against `deploy/nginx.conf`, counting each response body once, including workers and fonts. Measure the optional views separately. At `0506f5d2` a local Chromium load at 1440 × 900 needed 17 responses and 3,398,539 bytes, of which the compiler and language server accounted for 2,212,441. Both the page and its worker initialized the compiler, with one download between them.

## Approaches

The first pass combines a small source cleanup with changes to the assets the site delivers. Sharing the repeated machine panel setup reduces the number of places a layout change must reach. Most of the transfer saving comes from the font and compression. Keep the default editor's imports synchronous: deferring Vim or changing worker boundaries could affect the first keypress or the handling of a failed load.

A different Rust release profile made the two startup modules smaller, but changed the size distribution that the compiler's inlining test depends on. Leave wasm binaries, exports, stack settings, compilation flags and that test alone. The compiler's wrappers also appear in two JavaScript contexts; sharing their mutable state would be unsafe.

## Changes and checks

1. Share the rxm, clif and asm listing, stack and heap layout. Keep each pane's values, names, widths, saved state, focus and event order. Preserve asm's access to the row and panel stack when the target changes.
2. Keep the five STIX Two Math characters `→↗▾◐⚠` at `size-adjust: 83%`, with their original metrics, outlines and hinting. Check in a reproducible WOFF2 subset as a separate, cacheable asset. Preserve the font licence, attribution and the other styles' ability to skip the file. Compare widths and pixels in Chromium and Firefox.
3. Have the image build precompress the site's compressible outputs once at gzip level 9. Serve them with nginx's static gzip module, retaining uncompressed files and dynamic fallback, content types, URL paths, cache policy and handling of missing assets. Check both encodings and the `Vary` header on a running image.
4. Give the tree-sitter JavaScript runtime its own statically imported chunk. This confines its direct `eval` calls so the rest of the app can use shorter names. Compare total JavaScript across chunks and check highlighting for all three languages, including a failed runtime fetch.

The original estimate for the font and precompression together was about 770 kB per cold Instrument load. Count actual requests again on the resulting build. This is a comparison on the local server; a reverse proxy can choose a different encoding.
