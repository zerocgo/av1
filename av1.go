package av1

import stdimage "image"

// DefaultEncodeOptions returns balanced AVIF encoding options (quality 75,
// speed 6, YCbCr color model, cleaned unassociated alpha, auto thread count).
func DefaultEncodeOptions() EncodeOptions {
	return EncodeOptions{
		Quality:        75,
		AlphaQuality:   0,
		Speed:          6,
		ColorModel:     ColorModelYCbCr{},
		AlphaColorMode: AlphaColorModeUnassociatedClean{},
		Threads:        0,
	}
}

func normalizeOptions(opts EncodeOptions) EncodeOptions {
	if opts.ColorModel == nil {
		opts.ColorModel = ColorModelYCbCr{}
	}
	if opts.AlphaColorMode == nil {
		opts.AlphaColorMode = AlphaColorModeUnassociatedClean{}
	}
	return opts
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
	if img == nil {
		return nil, Av1ErrorInvalidDimensions{Width: 0, Height: 0}
	}
	b := img.Bounds()
	w, h := b.Dx(), b.Dy()
	pix := packedRGBA(img.Pix, img.Stride, w, h)
	return encodeRGBAOwned(w, h, pix, normalizeOptions(opts))
}

// EncodeRGBA encodes a premultiplied Go *image.RGBA into an AVIF image,
// setting AlphaColorMode to AlphaColorModePremultiplied.
func EncodeRGBA(img *stdimage.RGBA, opts EncodeOptions) ([]byte, error) {
	if img == nil {
		return nil, Av1ErrorInvalidDimensions{Width: 0, Height: 0}
	}
	opts = normalizeOptions(opts)
	opts.AlphaColorMode = AlphaColorModePremultiplied{}
	b := img.Bounds()
	w, h := b.Dx(), b.Dy()
	pix := packedRGBA(img.Pix, img.Stride, w, h)
	return encodeRGBAOwned(w, h, pix, opts)
}
