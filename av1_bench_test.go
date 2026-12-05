package av1

import "testing"

func BenchmarkEncodeRgba256Speed10(b *testing.B) {
	initTestLib(b)
	img := makeTestNRGBA(256, 256, false)
	opts := DefaultEncodeOptions()
	opts.Speed = 10
	opts.Quality = 80
	opts.BitDepth = BitDepthEight

	b.SetBytes(int64(len(img.Pix)))
	b.ResetTimer()
	for b.Loop() {
		ob, err := EncodeRgba(256, 256, img.Pix, opts)
		if err != nil {
			b.Fatalf("EncodeRgba: %v", err)
		}
		ob.Close()
	}
}

func BenchmarkEncodeRgba256Speed6(b *testing.B) {
	initTestLib(b)
	img := makeTestNRGBA(256, 256, false)
	opts := DefaultEncodeOptions()
	opts.Speed = 6
	opts.Quality = 80
	opts.BitDepth = BitDepthEight

	b.SetBytes(int64(len(img.Pix)))
	b.ResetTimer()
	for b.Loop() {
		ob, err := EncodeRgba(256, 256, img.Pix, opts)
		if err != nil {
			b.Fatalf("EncodeRgba: %v", err)
		}
		ob.Close()
	}
}

func BenchmarkProbeAvif(b *testing.B) {
	initTestLib(b)
	img := makeTestNRGBA(64, 64, false)
	opts := DefaultEncodeOptions()
	opts.Speed = 10
	opts.Threads = 1
	opts.BitDepth = BitDepthEight
	avifData, err := EncodeNRGBA(img, opts)
	if err != nil {
		b.Fatalf("EncodeNRGBA: %v", err)
	}

	b.ResetTimer()
	for b.Loop() {
		if _, err := Probe(avifData); err != nil {
			b.Fatalf("Probe: %v", err)
		}
	}
}
