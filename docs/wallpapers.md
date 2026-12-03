# Live wallpapers

KwickOS ships animated wallpapers that are drawn by the GPU: Aurora, Liquid, Bokeh, Dunes, Caustics, Starfield, Horizon and Folds. Each one follows the accent color and the light or dark appearance, drifts toward dusk and night colors with the clock, and leans a little toward the pointer. Anyone can add a new one through a pull request.

## Using them

**Plasma (Cupertino, Redmond and Helsinki layouts).** Right-click the desktop, choose **Desktop and Wallpaper**, and pick **Live (KwickOS)** as the wallpaper type. The page shows every wallpaper as a thumbnail, with the selected one playing. You can also set:

| Setting | What it does |
|---|---|
| Speed, Intensity | Slide from the wallpaper's minimum to its maximum; the middle is the author's default |
| Animate slowly | Off keeps a still frame that still follows the accent and appearance |
| Follow the pointer | A gentle parallax toward the pointer while it is over the desktop |
| Follow the time of day | Light appearance slides toward night colors after sunset, and the accent warms at dawn and dusk |
| Frame rate | 15, 30 (default) or 60 frames per second at most |
| Quality | Internal resolution: a quarter, half (default), three quarters or full, scaled up smoothly |
| Hold still | A still frame while a maximized or full screen window covers the desktop, on battery power, and when the session has been idle for 5 minutes or is locked |
| Lock screen | Puts the still image of the chosen wallpaper on the lock screen |

The desktop context menu has **Pause Animation**. None of the live wallpapers is the default; the layouts keep their own still images.

**From a terminal**, in any session:

```sh
kwick-wallpaper list            # identifier, name, author
kwick-wallpaper set dunes       # live on Plasma, the still image on GNOME, Hyprland and sway
kwick-wallpaper still dunes     # the still image everywhere
```

**GNOME** lists the still images under Settings > Appearance, with separate light and dark versions. **Hyprland and sway** use `kwick-wallpaper set`; the choice survives switching layout or appearance.

## How it stays cheap

The shader is drawn into a texture at half the screen size by default and scaled up, at most 30 times a second. Nothing is drawn while it holds still, so a covered desktop, a laptop on battery or an idle session costs nothing. When the animation stops, the last frame is redrawn once at full resolution. If a shader cannot be loaded, the still image is shown instead.

## Submitting a wallpaper

A wallpaper is one folder with two files, plus an optional preview:

```
wallpapers/community/<id>/
  manifest.json   name, author, license, tags, parameter ranges
  shader.frag     the fragment shader, Qt 6 GLSL 440
  preview.png     optional, at most 1920x1080 and 1 MB
```

### 1. Start from the template

```sh
cp -r wallpapers/template wallpapers/community/my-wallpaper
```

The folder name must equal the `id` in the manifest: 3 to 32 lowercase letters, digits and dashes, starting with a letter.

### 2. Fill in the manifest

```json
{
  "id": "my-wallpaper",
  "name": "My Wallpaper",
  "description": "One sentence about what it shows",
  "author": "Your Name",
  "url": "https://github.com/your-name",
  "license": "CC0-1.0",
  "tags": ["abstract"],
  "parameters": {
    "speed": {"min": 0.2, "max": 3.0, "default": 1.0},
    "intensity": {"min": 0.1, "max": 1.0, "default": 0.6}
  },
  "time": 20
}
```

- `license` must be one of `CC0-1.0`, `CC-BY-4.0`, `CC-BY-3.0`, `MIT`, `MIT-0`, `0BSD`, `ISC`, `BSD-2-Clause`, `BSD-3-Clause`, `Zlib` or `Apache-2.0`. The work must be your own.
- `parameters.speed` multiplies the clock; `parameters.intensity` is passed to the shader as `intensity`. Both sliders map their left end to `min`, the middle to `default` and the right end to `max`. Values are between 0 and 4.
- `time` (optional, default 20) is the moment of the animation used for the still image, the thumbnails and the first frame.
- `description` (160 characters), `url` (https only) and `time` are optional. The full schema is [wallpapers/manifest.schema.json](../wallpapers/manifest.schema.json).

### 3. Write the shader

The shader must begin with exactly this header; `python3 scripts/wallpaper-catalogue.py header` prints it:

```glsl
#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float time;
    float intensity;
    float dark;
    vec2 resolution;
    vec2 mouse;
    vec4 accent;
};
```

| Uniform | Meaning |
|---|---|
| `qt_TexCoord0` | 0 to 1 across the screen, origin at the top left |
| `time` | Seconds, already scaled by the speed setting; starts at the manifest's `time` |
| `intensity` | From the intensity slider, within your range |
| `dark` | 0 in the light appearance, 1 in dark; values in between at dusk when following the time of day |
| `resolution` | Size in pixels of what is being drawn, which is usually half the screen |
| `mouse` | Pointer position from 0 to 1, eased; 0.5, 0.5 when the pointer is away or parallax is off |
| `accent` | The accent color, with dawn and dusk warmth mixed in |

Rules the checker enforces:

- No textures, samplers, images, storage buffers or extra uniforms; everything must come from the block above.
- `for` loops only, with an `int` counter and a constant bound of at most 64 iterations; at most 8 loops; no `while`.
- No `discard`, no depth writes, no derivatives (`dFdx`, `dFdy`, `fwidth`), no `#extension`, `#include` or `#pragma`.
- At most 16 KB and 400 lines of printable ASCII.
- Write an opaque color multiplied by `qt_Opacity`.
- It must compile for OpenGL ES 2 and 3 and desktop OpenGL, so stick to functions GLSL ES 1.00 has (for example, no `tanh`).
- A frame at 960x540 must take less than 120 ms on Mesa's software renderer, measured against an empty shader. The built-in wallpapers take well under that; a GPU draws the same frame in well under a millisecond.

Tips for a wallpaper people keep: aim for slow, calm motion that is pleasant when nothing moves; look good in both `dark` 0 and 1; use `accent` as a tint rather than the main color; add a dither of half a step (`(hash(gl_FragCoord.xy) - 0.5) / 255.0`) to hide banding; keep parallax to a few hundredths of the screen.

### 4. Check it locally

You need Python 3 and, to compile and render, Qt 6's shader baker and test runner. On Debian 13 or KwickOS:

```sh
sudo apt install qt6-shader-baker qt6-declarative-dev-tools qml6-module-qtquick qml6-module-qttest xvfb xauth libgl1-mesa-dri
python3 scripts/wallpaper-catalogue.py validate wallpapers/community/my-wallpaper
python3 scripts/wallpaper-catalogue.py validate wallpapers/community/my-wallpaper --render /tmp/my-wallpaper --report /tmp/my-wallpaper/report.md
```

The second command writes light and dark thumbnails to `/tmp/my-wallpaper/previews/` and the frame time to the report. Without the Qt tools, use Docker:

```sh
docker run --rm -v "$PWD:/w" -w /w debian:trixie sh -c 'apt-get update -qq && apt-get install -y -qq python3 qt6-shader-baker qt6-declarative-dev-tools qml6-module-qtquick qml6-module-qttest xvfb xauth libgl1-mesa-dri >/dev/null && python3 scripts/wallpaper-catalogue.py validate wallpapers/community/my-wallpaper --render out/my-wallpaper'
```

To try it on a running KwickOS desktop, build the whole catalogue into a scratch root and copy the plugin over the installed one:

```sh
python3 scripts/wallpaper-catalogue.py build --dest /tmp/walls
sudo cp -r /tmp/walls/usr/. /usr/
```

Then pick it in Desktop and Wallpaper.

### 5. Open a pull request

Commit only your folder under `wallpapers/community/`. The **wallpapers** workflow validates the manifest, compiles the shader, renders light and dark thumbnails, times a frame and posts the result as a comment on the pull request; the thumbnails are attached to the workflow run. A maintainer reviews how it looks and behaves.

Once merged, the next desktop build compiles it into the catalogue (`scripts/mkwallpapers.sh`, called from `scripts/mkdesktoppkg.sh` and the desktop image's Dockerfile), renders its still images, and ships it in `kwick-desktop`. It reaches every KwickOS desktop with the next update and appears in the picker marked Community with your name.

## Layout of the code

| Path | What it is |
|---|---|
| `wallpapers/builtin/`, `wallpapers/community/` | Wallpaper sources |
| `wallpapers/template/` | The starting point for a submission |
| `wallpapers/manifest.schema.json` | The manifest's JSON schema |
| `scripts/wallpaper-catalogue.py` | Validator, compiler, renderer and packager |
| `scripts/mkwallpapers.sh` | Installs the tools if needed and builds the catalogue into a root |
| `desktop/rootfs/usr/share/plasma/wallpapers/org.kwickos.procedural/` | The Plasma wallpaper plugin; the build adds `contents/shaders/`, `contents/previews/` and `contents/ui/Catalogue.js` |
| `/usr/share/wallpapers/KwickLive-<id>/` | Still images in light (`images/`) and dark (`images_dark/`), for the lock screen, the login screen, GNOME, Hyprland and sway |
| `desktop/rootfs/usr/bin/kwick-wallpaper` | Command line chooser |
| `.github/workflows/wallpapers.yml`, `wallpapers-comment.yml` | Pull request checks and the result comment |
