package av1

import (
	"bytes"
	"context"
	"errors"
	stdimage "image"
	"image/color"
	"math"
	"os"
	"testing"

	scarf "github.com/ekesti/scarf/runtime"
)

func initTestLib(t testing.TB) {
	t.Helper()
	if p := os.Getenv("SCARF_TEST_LIB"); p != "" {
		SetDefaultOptions(scarf.WithPath(p))
		if err := Init(); err != nil {
			t.Fatalf("Init(%s): %v", p, err)
		}
		return
	}
	if err := Init(); err != nil {
		if os.Getenv("SCARF_REQUIRE_EMBEDDED") != "" {
			t.Fatalf("Init (embedded required): %v", err)
		}
		t.Skipf("native library unavailable (set SCARF_TEST_LIB or embed library): %v", err)
	}
}

func makeTestNRGBA(w, h int, transparent bool) *stdimage.NRGBA {
	img := stdimage.NewNRGBA(stdimage.Rect(0, 0, w, h))
	for y := range h {
		for x := range w {
			a := uint8(255)
			if transparent && x >= w/2 {
				a = 128
			}
			img.SetNRGBA(x, y, color.NRGBA{
				R: uint8(x * 8),
				G: uint8(y * 8),
				B: 180,
				A: a,
			})
		}
	}
	return img
}

func makeTestRGBA(w, h int) *stdimage.RGBA {
	img := stdimage.NewRGBA(stdimage.Rect(0, 0, w, h))
	for y := range h {
		for x := range w {
			a := uint8(255)
			if x >= w/2 {
				a = 128
			}
			img.SetRGBA(x, y, color.RGBA{
				R: uint8((x * 8 * int(a)) / 255),
				G: uint8((y * 8 * int(a)) / 255),
				B: uint8((180 * int(a)) / 255),
				A: a,
			})
		}
	}
	return img
}

func assertProbe(t testing.TB, data []byte, want AvifInfo) {
	t.Helper()
	info, err := Probe(data)
	if err != nil {
		t.Fatalf("Probe: %v", err)
	}
	if info != want {
		t.Fatalf("Probe = %+v, want %+v", info, want)
	}
}

func TestEncodeBitDepthsAndProbe(t *testing.T) {
	initTestLib(t)

	const w, h = 32, 24
	transparent := makeTestNRGBA(w, h, true)
	opaque := makeTestNRGBA(w, h, false)
	premul := makeTestRGBA(w, h)

	// 8-bit transparent NRGBA.
	opts8 := DefaultEncodeOptions()
	opts8.Speed = 10
	opts8.Threads = 1
	opts8.BitDepth = BitDepthEight

	avif8, err := EncodeNRGBA(transparent, opts8)
	if err != nil {
		t.Fatalf("EncodeNRGBA 8-bit: %v", err)
	}
	assertProbe(t, avif8, AvifInfo{Width: w, Height: h, HasAlpha: true, BitDepth: 8})

	// 10-bit transparent NRGBA.
	opts10 := opts8
	opts10.BitDepth = BitDepthTen

	avif10, err := EncodeNRGBA(transparent, opts10)
	if err != nil {
		t.Fatalf("EncodeNRGBA 10-bit: %v", err)
	}
	assertProbe(t, avif10, AvifInfo{Width: w, Height: h, HasAlpha: true, BitDepth: 10})

	// Opaque NRGBA with BitDepthAuto drops the alpha channel and encodes at 10-bit.
	optsAuto := opts8
	optsAuto.BitDepth = BitDepthAuto
	avifOpaque, err := EncodeNRGBA(opaque, optsAuto)
	if err != nil {
		t.Fatalf("EncodeNRGBA opaque: %v", err)
	}
	assertProbe(t, avifOpaque, AvifInfo{Width: w, Height: h, HasAlpha: false, BitDepth: 10})

	// Strided sub-image handling.
	sub := transparent.SubImage(stdimage.Rect(4, 4, 20, 20)).(*stdimage.NRGBA)
	avifSub, err := EncodeNRGBA(sub, opts8)
	if err != nil {
		t.Fatalf("EncodeNRGBA sub-image: %v", err)
	}
	assertProbe(t, avifSub, AvifInfo{Width: 16, Height: 16, HasAlpha: true, BitDepth: 8})

	// Premultiplied *image.RGBA.
	avifRGBA, err := EncodeRGBA(premul, opts10)
	if err != nil {
		t.Fatalf("EncodeRGBA: %v", err)
	}
	assertProbe(t, avifRGBA, AvifInfo{Width: w, Height: h, HasAlpha: true, BitDepth: 10})
}

func TestEncodeRgbAndAsync(t *testing.T) {
	initTestLib(t)

	const w, h = 32, 32
	rgb := make([]byte, w*h*3)
	for y := range h {
		for x := range w {
			i := (y*w + x) * 3
			rgb[i] = uint8(x * 8)
			rgb[i+1] = uint8(y * 8)
			rgb[i+2] = 96
		}
	}

	opts := DefaultEncodeOptions()
	opts.Speed = 10
	opts.Threads = 1
	opts.BitDepth = BitDepthEight
	opts.ColorModel = ColorModelRgb

	ob, err := EncodeRgb(w, h, rgb, opts)
	if err != nil {
		t.Fatalf("EncodeRgb: %v", err)
	}
	assertProbe(t, ob.Bytes(), AvifInfo{Width: w, Height: h, HasAlpha: false, BitDepth: 8})
	ob.Close()

	obAsync, err := EncodeRgbAsync(context.Background(), w, h, rgb, opts)
	if err != nil {
		t.Fatalf("EncodeRgbAsync: %v", err)
	}
	assertProbe(t, obAsync.Bytes(), AvifInfo{Width: w, Height: h, HasAlpha: false, BitDepth: 8})
	obAsync.Close()
}

func TestEncodeNRGBAWriterAndProbeReader(t *testing.T) {
	initTestLib(t)

	const w, h = 24, 16
	img := makeTestNRGBA(w, h, true)
	opts := DefaultEncodeOptions()
	opts.Speed = 10
	opts.Threads = 1
	opts.BitDepth = BitDepthTen

	var buf bytes.Buffer
	if err := EncodeNRGBAWriter(&buf, img, opts); err != nil {
		t.Fatalf("EncodeNRGBAWriter: %v", err)
	}

	info, err := ProbeReader(&buf)
	if err != nil {
		t.Fatalf("ProbeReader: %v", err)
	}
	want := AvifInfo{Width: w, Height: h, HasAlpha: true, BitDepth: 10}
	if info != want {
		t.Fatalf("ProbeReader = %+v, want %+v", info, want)
	}
}

func TestEncodeNRGBAContextAndCancel(t *testing.T) {
	initTestLib(t)

	const w, h = 32, 32
	img := makeTestNRGBA(w, h, true)
	opts := DefaultEncodeOptions()
	opts.Speed = 10
	opts.Threads = 1
	opts.BitDepth = BitDepthEight

	avifData, err := EncodeNRGBAContext(context.Background(), img, opts)
	if err != nil {
		t.Fatalf("EncodeNRGBAContext: %v", err)
	}
	assertProbe(t, avifData, AvifInfo{Width: w, Height: h, HasAlpha: true, BitDepth: 8})

	// Pre-canceled context returns context.Canceled immediately.
	ctx, cancel := context.WithCancel(context.Background())
	cancel()

	if _, err := EncodeNRGBAContext(ctx, img, opts); !errors.Is(err, context.Canceled) {
		t.Fatalf("EncodeNRGBAContext(canceled) = %v, want context.Canceled", err)
	}
	if _, err := EncodeRgbaAsync(ctx, w, h, img.Pix, opts); !errors.Is(err, context.Canceled) {
		t.Fatalf("EncodeRgbaAsync(canceled) = %v, want context.Canceled", err)
	}
}

func TestEncodeAndProbeErrors(t *testing.T) {
	initTestLib(t)

	opts := DefaultEncodeOptions()
	opts.Speed = 10

	// Invalid dimensions.
	_, err := EncodeRgba(0, 32, nil, opts)
	var dimErr Av1ErrorInvalidDimensions
	if !errors.As(err, &dimErr) || dimErr.Width != 0 || dimErr.Height != 32 {
		t.Fatalf("expected Av1ErrorInvalidDimensions{0, 32}, got %T (%v)", err, err)
	}

	_, err = EncodeRgb(32, 0, nil, opts)
	if !errors.As(err, &dimErr) || dimErr.Width != 32 || dimErr.Height != 0 {
		t.Fatalf("expected Av1ErrorInvalidDimensions{32, 0}, got %T (%v)", err, err)
	}

	_, err = EncodeNRGBA(nil, opts)
	if !errors.As(err, &dimErr) || dimErr.Width != 0 || dimErr.Height != 0 {
		t.Fatalf("expected Av1ErrorInvalidDimensions{0, 0}, got %T (%v)", err, err)
	}

	// Buffer too small.
	_, err = EncodeRgba(16, 16, make([]byte, 12), opts)
	var smallErr Av1ErrorBufferTooSmall
	if !errors.As(err, &smallErr) || smallErr.Need != 16*16*4 || smallErr.Got != 12 {
		t.Fatalf("expected Av1ErrorBufferTooSmall{Need: 1024, Got: 12}, got %T (%v)", err, err)
	}

	_, err = EncodeRgb(16, 16, make([]byte, 12), opts)
	if !errors.As(err, &smallErr) || smallErr.Need != 16*16*3 || smallErr.Got != 12 {
		t.Fatalf("expected Av1ErrorBufferTooSmall{Need: 768, Got: 12}, got %T (%v)", err, err)
	}

	// Non-finite quality returns typed Encode error.
	badOpts := opts
	badOpts.Quality = float32(math.NaN())
	_, err = EncodeRgba(4, 4, make([]byte, 64), badOpts)
	var encErr Av1ErrorEncode
	if !errors.As(err, &encErr) {
		t.Fatalf("expected Av1ErrorEncode, got %T (%v)", err, err)
	}

	// Invalid AVIF inputs return Av1ErrorInvalidAvif.
	var avifErr Av1ErrorInvalidAvif
	if _, err := Probe(nil); !errors.As(err, &avifErr) {
		t.Fatalf("Probe(nil): expected Av1ErrorInvalidAvif, got %T (%v)", err, err)
	}
	if _, err := Probe([]byte("\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")); !errors.As(err, &avifErr) {
		t.Fatalf("Probe(PNG): expected Av1ErrorInvalidAvif, got %T (%v)", err, err)
	}
}
