# Hardware artwork and rendering

SeedBench uses the checked-in WebP files in `desktop-native/assets/hardware`. Building and running the desktop client requires neither Python imaging packages nor Blender for the artwork. All imaging tools here are for production and review. The separate emulator host still needs Python.

## Reproduce

Run from the checkout root. Tested with Blender 4.5.3 LTS, its bundled Python and Cycles, and host Python with Pillow's WebP encoder. Use Blender 4.5 LTS for the node and color-management names in this recipe.

```sh
python -m pip install Pillow
python hardware-assets/scripts/build_assets.py --samples 20 --cpu
python hardware-assets/scripts/export_assets.py
python hardware-assets/scripts/validate_assets.py
```

Omit `--cpu` for device detection (OptiX, CUDA, HIP, Metal, oneAPI, CPU fallback). The launcher checks PATH and the Windows Blender Foundation installation. Pass `--blender PATH` for another binary. Each generated JSON sidecar records the actual Blender version, selected device, camera resolution, samples, object count and any board anchors. If a driver enumerates a device but fails during a render, rerun with `--cpu`. Use `--output out/study pot encoder` to work on individual models separately. For a quick preview, add `--proof --samples 6` before component names. Proofs use delivery resolution in a sibling proof directory. The exporter uses the complete default studio directory.

Open any `out/m185/studio/*.blend` and select camera view, then F12. Each scene contains editable geometry, local materials, modifiers, area lights and an orthographic camera. No linked photograph, mesh download, HDRI, add-on or external font file is needed. Blender's built-in text is used for labels. Compressed scene saves may produce local .blend1 backups. The source tree contains the generators and runtime images. Keep regenerated scenes local and open them with script auto-execution disabled.

## Art direction and files

- `studio.py` creates a transparent Cycles scene. AgX Medium High Contrast, fixed seed 184, exposure +0.55, denoising, adaptive threshold 0.018, five bounces, area key to upper left, side card, cool fill, strip and reflection card. A gradient in the glossy environment provides low-angle reflection bands for metals below the horizon. Occlusion comes from actual geometry. The thin underside shadow is composited separately in the client.
- `controls.py` builds revolved profiles, knurls, bores, mounting hardware, molded controls, the lens and internal electrodes. `boards.py` builds the mask, plated drills, connector relief, packages and header geometry. Dimensions, local pivots and assembly conventions live in `layout.py`. +X right, +Y down in the layout, +Z toward the camera. Blender Y is negated once. Board units are 0.1 mm. Controls use 0.2 mm per unit to fit the existing workspace. The virtual layout is a schematic bench with enlarged controls, unsuitable for mechanical design.
- `render.py` writes 16-bit RGBA masters at twice delivery width and height. Pillow reads RGBA8, premultiplies before Lanczos reduction, then returns to straight alpha for lossless WebP. The interchangeable blue cap changes only the color channels. Emission and shadow are radial coverage masks. Pixel identity may vary with device, denoiser and encoder versions. Regenerate and validate the manifest and images together.
- `validate_assets.py` verifies metadata, files, hashes, transparent perimeter, alpha range, anchors, contact colors, USB overhang or relief, and budgets. The PNG diagnostics in `out/m185/diagnostics` are outside the application. Run the Rust tests for independent agreement with the electrical model.
- Native screenshots can be regenerated with the prepared examples and the desktop’s optional `--gallery` argument. The renderer saves them under `out/m185/after`.

See [provenance](PROVENANCE.md) and [desktop integration](../desktop-native/README.md). The original procedural sources, artwork and runtime layers use [Apache-2.0](../LICENSE). See [the project licensing scope](../docs/licensing.md).

## Editable delivery

A full build additionally writes studio.blend with all 23 materials on named swatches and the five-light rig. Use File → Append to reuse them. Blender keeps just the assigned materials in each independent component scene. The Windows production run used host Python 3.14.0, Pillow 12.1.0 and Blender 4.5.3 LTS build 67807e1800cc. The checked-in images used the CPU recipe above.

For distribution, Python 3.14's standard Zstandard decoder can make uncompressed, portable copies with the factory file browser's local Documents preference cleared. This optional packaging operation has a separate output folder. Recheck the copies using Blender before sharing.

```sh
python hardware-assets/scripts/distribute_scenes.py
blender --background --factory-startup --python-exit-code 1 --python hardware-assets/scripts/check_scenes.py -- out/m185/editable
```
