"""Synthetic local diagrams, inline Word images in distinct OPC stories."""
from pathlib import Path
from io import BytesIO
from PIL import Image,ImageDraw
from docx import Document
from docx.shared import Cm
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
out=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/inline-image.docx"
a=Image.new("RGBA",(120,60),"white");draw=ImageDraw.Draw(a);draw.rectangle((3,3,116,56),outline="#0a45a5",width=3);draw.line([(8,49),(32,22),(58,35),(94,8)],fill="#0a45a5",width=4);draw.rectangle((101,10,108,45),fill="#e02835")
b=Image.new("RGB",(80,40),"white");draw=ImageDraw.Draw(b);draw.ellipse((4,4,36,36),fill="#18864e");draw.rectangle((42,7,76,33),fill="#dd8a22")
def data(img,fmt):
 stream=BytesIO();img.save(stream,format=fmt);return stream.getvalue()
png=data(a,"PNG");jpeg=data(b,"JPEG")
def add(run,raw,w):
 run.add_picture(BytesIO(raw),width=Cm(w))
d=Document();s=d.sections[0];s.page_width=Cm(14.8);s.page_height=Cm(21);s.left_margin=s.right_margin=Cm(1.6);s.top_margin=Cm(2.8);s.bottom_margin=Cm(2.4)
s.header_distance=s.footer_distance=Cm(.6)
h=s.header.paragraphs[0];h.alignment=WD_ALIGN_PARAGRAPH.CENTER;h.add_run("Đầu trang ");add(h.add_run(),png,1.27)
f=s.footer.paragraphs[0];f.add_run("Chân trang ");add(f.add_run(),jpeg,1.27)
field=OxmlElement("w:fldSimple");field.set(qn("w:instr"),"PAGE");r=OxmlElement("w:r");t=OxmlElement("w:t");t.text="1";r.append(t);field.append(r);f._p.append(field)
d.add_paragraph("ẢNH DOCX TỔNG HỢP")
p=d.add_paragraph();p.alignment=WD_ALIGN_PARAGRAPH.CENTER;add(p.add_run(),png,2.54)
p=d.add_paragraph();r=p.add_run("TRƯỚC ẢNH ");add(r,jpeg,1.27);r.add_text(" SAU ẢNH")
tb=d.add_table(rows=1,cols=2);tb.cell(0,0).text="Bảng"
add(tb.cell(0,1).paragraphs[0].add_run(),png,1.27)
d.add_paragraph("DÒNG AN TOÀN")
d.save(out);print(out)
