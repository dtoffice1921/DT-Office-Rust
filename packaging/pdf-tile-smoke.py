"""Create an entirely synthetic PDF exercising dense, odd-sized raster tiles."""
import sys, zlib
from pathlib import Path

W, H = 383, 253
pixels = bytearray()
for y in range(H):
    for x in range(W):
        # Large RGB regions with high local detail, so sparse span cap is
        # exceeded and every power-of-two tile seam is exercised.
        base = 145 + ((x * 13 + y * 17) % 100)
        other = 18 + ((x * 7 + y * 11) % 60)
        rgb = [other, other, other]
        rgb[min(x * 3 // W, 2)] = base
        pixels.extend(rgb)
def stream(payload, dictionary=b""):
    return b"<< /Length %d " % len(payload) + dictionary + b" >>\nstream\n" + payload + b"\nendstream"
contents = b"BT /F1 23 Tf 45 530 Td (Dense PDF tile smoke) Tj ET\nq 310 0 0 190 55 315 cm /Im1 Do Q\n"
objects = [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 595] /Resources << /Font << /F1 4 0 R >> /XObject << /Im1 5 0 R >> >> /Contents 6 0 R >>",
    b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    stream(zlib.compress(pixels,9), b"/Type /XObject /Subtype /Image /Width 383 /Height 253 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode"),
    stream(contents),
]
pdf = bytearray(b"%PDF-1.4\n")
offsets = [0]
for i, obj in enumerate(objects, 1):
    offsets.append(len(pdf))
    pdf += f"{i} 0 obj\n".encode() + obj + b"\nendobj\n"
xref = len(pdf)
pdf += f"xref\n0 {len(offsets)}\n0000000000 65535 f \n".encode()
for off in offsets[1:]:
    pdf += f"{off:010d} 00000 n \n".encode()
pdf += f"trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
Path(sys.argv[1]).write_bytes(pdf)
