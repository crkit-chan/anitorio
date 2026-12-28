# Anitorio

Anitorio is a spin-off project from [GIFtorio](https://giftor.io/).

[Anitorio](https://anitorio.vercel.app/) is a web application that converts animated GIFs / videos
into Factorio blueprints. The resulting blueprint creates an animated display
using the game's circuit network and lamps. It requires no mods - works on
vanilla Factorio version 2.0 and the Space Age DLC.
![example nyan gif](https://github.com/crkit-chan/anitorio/blob/main/public/assets/img/nyan.gif?raw=true)

## Features

- Convert animated GIFs to Factorio blueprints directly in your browser
- Optimised for GIFs, but supports almost all video formats
- Can automatically downscale videos
- Lots of configurable settings including frame rate, image size, signal presets, etc.
- Configurable power pole qualities to reduce dead pixels
- Maintains animation timing similar to the original GIF
- Supports different power pole qualities, including qualities provided by mods
- Supports using power poles + signals from external mods via signal presets
- Supports using small, medium, and large power poles as well as substations
- Superfast built-in JSON serialisation using byte-level buffers for highly used components.
  Other components use basic `serde_json` serialisation.
- Custom vendored JSON parser (Rust), loads 50 KiB of JSON signal data in 0.3ms.
- Uses a vendored version of `gzp` to provide parallel compression for WASM.
- Note: This project uses WASM32 SIMD + unsafe code.
- Streaming frame-output decoder to prevent RAM spikes. Theoretically can generate outputs for infinitely long videos.

### Colour Palette Quantisation

- To reduce size, the input video can be quantised using a vendored version of the `imagequant` crate.
- When using colour palettes, data is stored by their index in a colour, and then extracted
  using binary operations.

### Temporal Compression

Temporal compression samples frames at a fixed rate, storing pixels that didn't
change this sample in a **single** combinator for the sample (instead of being
duplicated across multiple combinators for each frame).

_N.B.: Temporal compression increases the total number of combinators required
in the blueprint._

Works better on longer videos with less movement. Size reduction varies from 1x
to 4x depending on the nature of the source video.

- For example, a sample window of 250 ms at 60fps will scan 15 frames at a time,
  storing any pixels that remained the same throughout those 15 frames in a
  single combinator.
- Window sizes (ms) can be tweaked for optimal compression.
- Longer windows could cache compress more pixels into a single combinator, but
  decreases the chances of finding such pixels that don't change.
- Smaller sizes increases the chances of finding non-changing pixels at a cost
  of reduced compression.

Temporal compression is a static compression technique, so it is possible to
seek to any frame at any point in time. This can greatly reduce blueprint sizes
(around x4), depending on the source GIF.

### Delta Compression

Delta compression stores the difference in raw pixel values between frames,
instead of the real frame data.

_N.B. Delta compression is volatile. Blueprints generated with delta compression
cannot be safely seeked, and must always be played from the beginning._

- Delta compression greatly reduces sizes (up to x10 smaller than uncompressed).
- Instead of storing the raw values of each frame, delta compression has each
  combinator store the difference required to obtain the desired pixel value.
- This means any pixels that don't change can be excluded entirely. This can
  give massive compression gains at a cost of not being able to seek safely, as
  a frame depends on state from all previous frames.

### Signal Sorting

In Factorio, signals come with a `type` and a `name` field. Anitorio uses a
pre-compiled list of all available signals to store the pixel data.

However, some signals take up more space in JSON as their `type` and `name`
field values are longer. E.g. `{ "type": "entity", "name": "red-chest" }` is
much shorter than
`{ "type": "entity", "name": "small-demolisher-expanding-ash-cloud-29" }`.

Because of this, we can sort the signals by the length of their `type` and
`name` fields, and prioritise signals with shorter names and types first.
Splitting the video segments reduces the total number of unique signals
required, allowing us to use lots of e.g. 300 small-length signals instead of
1000 long ones.

### Wire Settings

Lamp wires can be configured to use red or green wires. Their connection
direction can also be configured (horizontal or vertical).

### Server-Side Optimisations

Most content is streamed from the source instead of being accumulated into one
buffer. This allows processing larger GIFs. Anitorio can now support 13,000+
frame GIFs and a longest side up to 1,000 lamps.

- Includes a utility script that scans the byte-level frame data of the GIF /
  WebP, and can efficiently extract the total frame count and total duration.
- Video frames are streamed instead of accumulated into a single buffer, greatly
  reducing memory pressure. Note that for now, parallel processing is disabled.
- The output blueprint string is chunked and streamed directly to disk, instead
  of being serialised in one.
- JSON serialisation is chunked into groups of 1,000 entities, reducing memory
  pressure.
- Updated to use 13,341 available signals from Space Age (+80% more than old
  version, 3 signals reserved for internal calculations). Some signals don't
  show up at all in the Factorio GUI, but otherwise function as regular signals.

### Other

- Max size (longest side) increased to 1,080 - so big the entire screen cannot
  fit in min zoom in Editor mode
- Added support for resampling (`nearest`, `triangle`, `catrom`, `lanczos3`,
  `gaussian`).
- Settings are remembered between page reloads (using local storage).
- Automatically remembers the last uploaded file, and pre-populates the file
  upload. (Useful as a dev tool).
- Added direct JSON download mechanic for huge blueprints (>50 MB). Factorio has
  issues importing compressed blueprint strings if their sizes are very large,
  but can safely import JSON file (by dragging the file directly into Factorio;
  requires Factorio 2.0.25 or later).

## Prerequisites

For development:

- Rust (latest stable version)
- Node (latest LTS version)
- wasm-pack (`cargo install wasm-pack`)
- A web browser with WebAssembly support

## Development Setup

1. Clone this repository:

```bash
git clone https://github.com/crkit-chan/anitorio.git
cd anitorio
```

2. Install the nightly rustup toolchain + NPM dependencies

```bash
rustup toolchain install nightly
rustup component add rust-src --toolchain nightly
rustup target add wasm32-unknown-unknown --toolchain nightly
npm ci
```

3. Build and run:

```bash
npm run build:start:threads
```

4. Open your browser and navigate to `http://localhost:3000`

## Usage

1. Visit the website (or your local development server)
2. Upload your GIF file
3. Configure settings (frame rate, image size, etc.)
4. Click Generate
5. Copy the generated blueprint string
6. Import the blueprint string into Factorio

By default, the `npm run build:start:threads` builds with opt-level 2
and is optimised for balanced performance + low Rust compile times.

For maximum performance, use `npm run build:opt`.

## How It Works

The application:

1. Uses WebAssembly (compiled from Rust) to process GIFs efficiently in the
   browser
2. Loads and downscales the input GIF to a manageable size
3. Converts each frame into a series of circuit network signals
4. Creates a blueprint containing:
   - A grid of substations to power the display
   - Constant combinators to store pixel data
   - Decider combinators to control frame timing
   - A grid of lamps to display the image
5. Outputs an encoded blueprint string compatible with Factorio

## Limitations

- Maximum image size is limited by available signals, but more realistically by
  in-game performance.
- Higher resolution images will require more in-game entities and may impact
  performance.
- Browser must support WebAssembly.
- Longer GIFs at high resolutions can be very large (5GB+).

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.

## Credits

- [@colinchilds](https://github.com/colinchilds) for the original
  [GIFtorio](https://github.com/colinchilds/giftorio) project

## License

[MIT License](LICENSE)
