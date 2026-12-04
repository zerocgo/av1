### av1

[![CI](https://github.com/zerocgo/av1/actions/workflows/ci.yml/badge.svg)](https://github.com/zerocgo/av1/actions/workflows/ci.yml)
[![Go Reference](https://pkg.go.dev/badge/github.com/zerocgo/av1.svg)](https://pkg.go.dev/github.com/zerocgo/av1)

Zero-`cgo` Go bindings for [`ravif`](https://github.com/kornelski/cavif-rs) (pure-Rust 8/10-bit AVIF/AV1 image encoder powered by [`rav1e`](https://github.com/xiph/rav1e)) built with [`scarf`](https://github.com/ekesti/scarf).

Provides 8-bit and 10-bit AVIF encoding (sync and non-blocking cancellable async with `context.Context`), `io.Writer` / `io.Reader` helpers, and pure-Rust ISOBMFF header probing with `CGO_ENABLED=0` across 64-bit `linux`, `darwin`, and `windows` (`amd64` and `arm64`).

#### Usage

```sh
go get github.com/zerocgo/av1
```

##### Synchronous Encoding & Probing

```go
opts := av1.DefaultEncodeOptions()
opts.Quality = 80
opts.Speed = 6
opts.BitDepth = av1.BitDepthTen // BitDepthAuto, BitDepthEight, or BitDepthTen
opts.ColorModel = av1.ColorModelYCbCr
opts.AlphaColorMode = av1.AlphaColorModeUnassociatedClean

avifBytes, err := av1.EncodeNRGBA(img, opts)
if err != nil {
	log.Fatal(err)
}

info, err := av1.Probe(avifBytes)
if err != nil {
	log.Fatal(err)
}
fmt.Printf("%dx%d %d-bit alpha=%v\n", info.Width, info.Height, info.BitDepth, info.HasAlpha)
```

##### Streaming & Non-Blocking Async Encoding

```go
// Stream directly into an io.Writer without an extra Go byte-slice copy.
if err := av1.EncodeNRGBAWriter(file, img, opts); err != nil {
	log.Fatal(err)
}

// Offload encoding onto a Rust worker thread with context cancellation.
ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
defer cancel()

avifBytes, err := av1.EncodeNRGBAContext(ctx, img, opts)
if err != nil {
	log.Fatal(err)
}

// Probe an AVIF stream from any io.Reader.
info, err := av1.ProbeReader(bytes.NewReader(avifBytes))
```

For zero-copy encoding directly from raw pixel buffers, call `av1.EncodeRgba`, `av1.EncodeRgb`, `av1.EncodeRgbaAsync`, or `av1.EncodeRgbAsync` to receive a `*runtime.OwnedBytes` view backed by Rust memory.

### License

[MIT](LICENSE). Made by [Ray](https://github.com/so1ve) & [Ekesti Labs](https://github.com/ekesti) with ♥️
