### av1

[![CI](https://github.com/zerocgo/av1/actions/workflows/ci.yml/badge.svg)](https://github.com/zerocgo/av1/actions/workflows/ci.yml)
[![Go Reference](https://pkg.go.dev/badge/github.com/zerocgo/av1.svg)](https://pkg.go.dev/github.com/zerocgo/av1)

Zero-`cgo` Go bindings for [`ravif`](https://github.com/kornelski/cavif-rs) (pure-Rust AVIF/AV1 image encoder powered by [`rav1e`](https://github.com/xiph/rav1e)) built with [`scarf`](https://github.com/ekesti/scarf).

Encodes RGBA8, RGB8, `*image.NRGBA`, and `*image.RGBA` images to AVIF with `CGO_ENABLED=0` across 64-bit `linux`, `darwin`, and `windows` (`amd64` and `arm64`).

#### Usage

```sh
go get github.com/zerocgo/av1
```

```go
opts := av1.DefaultEncodeOptions()
opts.Quality = 80
opts.Speed = 6

avifBytes, err := av1.EncodeNRGBA(img, opts)
if err != nil {
	log.Fatal(err)
}
```

For zero-copy encoding directly from raw pixel buffers, call `av1.EncodeRgba(w, h, rgba, opts)` or `av1.EncodeRgb(w, h, rgb, opts)` to receive a `*runtime.OwnedBytes` view backed by Rust memory.

### License

[MIT](LICENSE). Made by [Ray](https://github.com/so1ve) & [Ekesti Labs](https://github.com/ekesti) with ♥️
