package av1

import (
	"bytes"
	"errors"
	stdimage "image"
	"image/color"
	"math"
	"os"
	"path/filepath"
	"testing"

	scarf "github.com/ekesti/scarf/runtime"
)

func testLibPath(t testing.TB) string {
	t.Helper()
	if p := os.Getenv("SCARF_TEST_LIB"); p != "" {
		return p
	}
	return filepath.Join("target", "release", scarf.PlatformLibFilename(DefaultLibName))
}

func initDefaultForTest(t testing.TB) {
	t.Helper()
	SetDefaultOptions(scarf.WithPath(testLibPath(t)))
	if err := Init(); err != nil {
		t.Fatalf("Init: %v", err)
	}
}

func assertAVIFHeader(t testing.TB, data []byte) {
	t.Helper()
	if len(data) < 12 {
		t.Fatalf("AVIF output too short: %d bytes", len(data))
	}
	if !bytes.Equal(data[4:8], []byte("ftyp")) {
		t.Fatalf("AVIF header[4:8] = %q, want %q", data[4:8], "ftyp")
	}
	if !bytes.Equal(data[8:12], []byte("avif")) {
		t.Fatalf("AVIF major brand[8:12] = %q, want %q", data[8:12], "avif")
	}
}

func TestEncodeNRGBAAndRGBA(t *testing.T) {
	initDefaultForTest(t)

	const w, h = 32, 32
	nrgba := stdimage.NewNRGBA(stdimage.Rect(0, 0, w, h))
	rgba := stdimage.NewRGBA(stdimage.Rect(0, 0, w, h))
	for y := range h {
		for x := range w {
			a := uint8(255)
			if x >= w/2 {
				a = 128
			}
			nrgba.SetNRGBA(x, y, color.NRGBA{
				R: uint8(x * 8),
				G: uint8(y * 8),
				B: 180,
				A: a,
			})
			rgba.SetRGBA(x, y, color.RGBA{
				R: uint8((x * 8 * int(a)) / 255),
				G: uint8((y * 8 * int(a)) / 255),
				B: uint8((180 * int(a)) / 255),
				A: a,
			})
		}
	}

	opts := DefaultEncodeOptions()
	opts.Speed = 10
	opts.Threads = 1

	avifNRGBA, err := EncodeNRGBA(nrgba, opts)
	if err != nil {
		t.Fatalf("EncodeNRGBA: %v", err)
	}
	assertAVIFHeader(t, avifNRGBA)

	// Verify sub-image (strided) handling works too.
	sub := nrgba.SubImage(stdimage.Rect(4, 4, 20, 20)).(*stdimage.NRGBA)
	avifSub, err := EncodeNRGBA(sub, opts)
	if err != nil {
		t.Fatalf("EncodeNRGBA sub-image: %v", err)
	}
	assertAVIFHeader(t, avifSub)

	avifRGBA, err := EncodeRGBA(rgba, opts)
	if err != nil {
		t.Fatalf("EncodeRGBA: %v", err)
	}
	assertAVIFHeader(t, avifRGBA)
}

func TestEncodeRgbAndOwnedBytes(t *testing.T) {
	initDefaultForTest(t)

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
	opts.ColorModel = ColorModelRgb{}

	ob, err := EncodeRgb(w, h, rgb, opts)
	if err != nil {
		t.Fatalf("EncodeRgb: %v", err)
	}
	defer ob.Close()
	assertAVIFHeader(t, ob.Bytes())
}

func TestEncodeErrors(t *testing.T) {
	initDefaultForTest(t)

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
}
