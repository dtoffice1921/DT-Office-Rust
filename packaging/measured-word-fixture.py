"""Synthetic long imported paragraph with several direct run styles."""
from pathlib import Path
from docx import Document
from docx.shared import Cm,Pt
from docx.enum.section import WD_SECTION
from docx.oxml import OxmlElement
from docx.oxml.ns import qn

p=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/measured-word.docx"
d=Document()
s=d.sections[0]
s.page_width=Cm(10.5);s.page_height=Cm(14.8)
s.top_margin=s.bottom_margin=s.left_margin=s.right_margin=Cm(1)
s.header_distance=s.footer_distance=Cm(.4)
s.header.paragraphs[0].text="Đầu trang mẫu"
f=s.footer.paragraphs[0];f.add_run("Trang ")
fld=OxmlElement("w:fldSimple");fld.set(qn("w:instr"),"PAGE");r=OxmlElement("w:r");t=OxmlElement("w:t");t.text="1";r.append(t);fld.append(r);f._p.append(fld)
para=d.add_paragraph()
para.paragraph_format.space_before=Pt(6);para.paragraph_format.space_after=Pt(8)
para.paragraph_format.line_spacing=1.15
# Every phrase is independently recognizable. Include combining and ZWJ
# clusters near wraps, and changing glyph widths and direct font sizes.
for i in range(1,73):
    r=para.add_run(f"M{i:02d} Vật lí: chuyển động đều, a\u0301 và 👩\u200d🔬, đo thời gian. ")
    r.font.name="Arial";r.font.size=Pt(10 if i%3 else 14)
    r.bold=i%3==0;r.italic=i%4==0
s2=d.add_section(WD_SECTION.NEW_PAGE)
s2.page_width=Cm(14.8);s2.page_height=Cm(10.5)
s2.header.is_linked_to_previous=False;s2.header.paragraphs[0].text="Phần B riêng"
num=OxmlElement("w:pgNumType");num.set(qn("w:start"),"7")
s2._sectPr.insert_element_before(num,"w:cols","w:formProt","w:vAlign","w:noEndnote","w:titlePg","w:textDirection","w:bidi","w:rtlGutter","w:docGrid")
d.add_paragraph("PHẦN B — GIỮ NGUYÊN")
d.save(p)
print(p)
