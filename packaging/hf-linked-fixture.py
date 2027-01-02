"""Public synthetic fixture for linked header/footer and inline image."""
from pathlib import Path
from io import BytesIO
from PIL import Image, ImageDraw
from docx import Document
from docx.shared import Cm
from docx.enum.section import WD_SECTION
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from docx.opc.constants import RELATIONSHIP_TYPE as RT

out=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/hf-linked-picture.docx"
d=Document()
s=d.sections[0]
s.page_width=Cm(21);s.page_height=Cm(29.7)
s.top_margin=Cm(3);s.bottom_margin=Cm(2);s.left_margin=Cm(2);s.right_margin=Cm(2)
p=s.header.paragraphs[0];p.add_run("Đầu trang chung").bold=True
img=Image.new("RGB",(80,32),"white")
draw=ImageDraw.Draw(img);draw.rectangle((1,1,78,30),outline="#214c85",width=2);draw.line([(4,26),(25,8),(44,22),(67,6)],fill="#214c85",width=3)
stream=BytesIO();img.save(stream,format="PNG");stream.seek(0)
s.header.add_paragraph().add_run().add_picture(stream,width=Cm(1.5))
hp=s.header.add_paragraph();hyperlink=OxmlElement("w:hyperlink");hyperlink.set(qn("r:id"),hp.part.relate_to("https://example.invalid/synthetic",RT.HYPERLINK,is_external=True))
run=OxmlElement("w:r");t=OxmlElement("w:t");t.text="Liên kết mẫu";run.append(t);hyperlink.append(run);hp._p.append(hyperlink)
f=s.footer.paragraphs[0];f.add_run("Trang ")
fld=OxmlElement("w:fldSimple");fld.set(qn("w:instr"),"PAGE")
r=OxmlElement("w:r");t=OxmlElement("w:t");t.text="1";r.append(t);fld.append(r);f._p.append(fld)
d.add_heading("Phần A",1);d.add_paragraph("Dữ liệu thử phần A.")
s2=d.add_section(WD_SECTION.NEW_PAGE)
assert s2.header.is_linked_to_previous and s2.footer.is_linked_to_previous
d.add_heading("Phần B",1);d.add_paragraph("Dữ liệu thử phần B.")
d.save(out)
print(out)
