package av1

import (
	"context"
	stdimage "image"
	"io"
)

// DefaultEncodeOptions returns balanced AVIF encoding options (quality 75,
// speed 6, auto 10-bit depth, YCbCr color model, cleaned unassociated alpha,
// and automatic thread count).
func DefaultEncodeOptions() EncodeOptions {
	return EncodeOptions{
		Quality:        75,
		AlphaQuality:   0,
		Speed:          6,
		BitDepth:       BitDepthAuto,
		ColorModel:     ColorModelYCbCr,
		AlphaColorMode: AlphaColorModeUnassociatedClean,
		Threads:        0,
	}
}

func packedRGBA(pix []byte, stride, w, h int) []byte {
	rowBytes := w * 4
	if w <= 0 || h <= 0 || stride == rowBytes {
		return pix
	}
	if len(pix) < (h-1)*stride+rowBytes {
		return pix
	}
	packed := make([]byte, rowBytes*h)
	for y := range h {
		copy(packed[y*rowBytes:(y+1)*rowBytes], pix[y*stride:y*stride+rowBytes])
	}
	return packed
}

func prepareNRGBA(img *stdimage.NRGBA) (int, int, []byte, error) {
	if img == nil {
		return 0, 0, nil, Av1ErrorInvalidDimensions{Width: 0, Height: 0}
	}
	b := img.Bounds()
	w, h := b.Dx(), b.Dy()
	if w <= 0 || h <= 0 {
		return 0, 0, nil, Av1ErrorInvalidDimensions{Width: uint32(max(w, 0)), Height: uint32(max(h, 0))}
	}
	return w, h, packedRGBA(img.Pix, img.Stride, w, h), nil
}

func encodeRGBAOwned(w, h int, pix []byte, opts EncodeOptions) ([]byte, error) {
	if w <= 0 || h <= 0 {
		return nil, Av1ErrorInvalidDimensions{Width: uint32(max(w, 0)), Height: uint32(max(h, 0))}
	}
	ob, err := EncodeRgba(uint32(w), uint32(h), pix, opts)
	if err != nil {
		return nil, err
	}
	defer ob.Close()

	out := make([]byte, len(ob.Bytes()))
	copy(out, ob.Bytes())
	return out, nil
}

// EncodeNRGBA encodes a non-premultiplied Go *image.NRGBA into an AVIF image.
func EncodeNRGBA(img *stdimage.NRGBA, opts EncodeOptions) ([]byte, error) {
	w, h, pix, err := prepareNRGBA(img)
	if err != nil {
		return nil, err
	}
	return encodeRGBAOwned(w, h, pix, opts)
}

// EncodeNRGBAWriter encodes a non-premultiplied Go *image.NRGBA and writes
// the resulting AVIF bytes directly to w.
func EncodeNRGBAWriter(w io.Writer, img *stdimage.NRGBA, opts EncodeOptions) error {
	width, height, pix, err := prepareNRGBA(img)
	if err != nil {
		return err
	}
	ob, err := EncodeRgba(uint32(width), uint32(height), pix, opts)
	if err != nil {
		return err
	}
	defer ob.Close()

	_, err = w.Write(ob.Bytes())
	return err
}

// EncodeNRGBAContext encodes a non-premultiplied Go *image.NRGBA on a Rust
// worker thread without blocking the calling OS thread, honoring cancellation
// via ctx.
func EncodeNRGBAContext(ctx context.Context, img *stdimage.NRGBA, opts EncodeOptions) ([]byte, error) {
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	w, h, pix, err := prepareNRGBA(img)
	if err != nil {
		return nil, err
	}
	ob, err := EncodeRgbaAsync(ctx, uint32(w), uint32(h), pix, opts)
	if err != nil {
		return nil, err
	}
	defer ob.Close()

	out := make([]byte, len(ob.Bytes()))
	copy(out, ob.Bytes())
	return out, nil
}

// EncodeRGBA encodes a premultiplied Go *image.RGBA into an AVIF image,
// setting AlphaColorMode to AlphaColorModePremultiplied.
func EncodeRGBA(img *stdimage.RGBA, opts EncodeOptions) ([]byte, error) {
	if img == nil {
		return nil, Av1ErrorInvalidDimensions{Width: 0, Height: 0}
	}
	opts.AlphaColorMode = AlphaColorModePremultiplied
	b := img.Bounds()
	w, h := b.Dx(), b.Dy()
	pix := packedRGBA(img.Pix, img.Stride, w, h)
	return encodeRGBAOwned(w, h, pix, opts)
}

// ProbeReader reads an AVIF stream from r and parses its ISOBMFF header
// metadata (dimensions, alpha presence, and bit depth).
func ProbeReader(r io.Reader) (AvifInfo, error) {
	data, err := io.ReadAll(r)
	if err != nil {
		return AvifInfo{}, err
	}
	return Probe(data)
}
