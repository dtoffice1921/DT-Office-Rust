"""Synthetic DOCX with deterministic supported print features."""
from docx import Document
from docx.shared import Cm,Pt,RGBColor
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.enum.section import WD_SECTION,WD_ORIENT
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from pathlib import Path

d=Document()
normal=d.styles['Normal'];normal.font.name='Open Sans';normal.font.size=Pt(11)
normal.paragraph_format.space_after=Pt(4);normal.paragraph_format.line_spacing=1.0
def geometry(s,landscape=False):
    s.orientation=WD_ORIENT.LANDSCAPE if landscape else WD_ORIENT.PORTRAIT
    s.page_width=Cm(21 if landscape else 14.8)
    s.page_height=Cm(14.8 if landscape else 21)
    s.top_margin=Cm(2.4);s.bottom_margin=Cm(2.4)
    s.left_margin=Cm(1.8);s.right_margin=Cm(1.8)
    s.header_distance=Cm(.7);s.footer_distance=Cm(.7)
def story(story,label,field=False):
    story.is_linked_to_previous=False
    p=story.paragraphs[0];p.style=normal;p.alignment=WD_ALIGN_PARAGRAPH.CENTER
    p.paragraph_format.space_after=Pt(0);p.add_run(label)
    if field:
        p.add_run(" ")
        fld=OxmlElement('w:fldSimple');fld.set(qn('w:instr'),' PAGE ')
        r=OxmlElement('w:r');t=OxmlElement('w:t');t.text='1';r.append(t);fld.append(r);p._p.append(fld)
sec=d.sections[0];geometry(sec);sec.different_first_page_header_footer=True
story(sec.header,"ĐẦU TRANG THƯỜNG A")
story(sec.first_page_header,"ĐẦU TRANG ĐẦU A")
story(sec.footer,"TRANG",True)
story(sec.first_page_footer,"TRANG ĐẦU",True)
p=d.add_paragraph();p.alignment=WD_ALIGN_PARAGRAPH.CENTER
r=p.add_run("VẬT LÍ NHIỆT – VIỆT NAM");r.font.size=Pt(17);r.bold=True;r.font.color.rgb=RGBColor(0x18,0x41,0x8a)
p=d.add_paragraph()
p.add_run("Dòng thường ");r=p.add_run("Đậm nghiêng");r.bold=True;r.italic=True
r=p.add_run(" gạch dưới.");r.underline=True;r.font.color.rgb=RGBColor(0x9d,0x14,0x14)
p=d.add_paragraph("Dòng một");p.add_run().add_break();p.add_run("Dòng hai")
d.add_paragraph("DÒNG AN TOÀN")
d.add_page_break()
d.add_paragraph("TRANG HAI – GIỮ NỘI DUNG")
p=d.add_paragraph("Câu dài có dấu tiếng Việt và ký hiệu Ω. "*18);p.alignment=WD_ALIGN_PARAGRAPH.JUSTIFY
s2=d.add_section(WD_SECTION.NEW_PAGE);geometry(s2,True);s2.different_first_page_header_footer=False
story(s2.header,"ĐẦU TRANG B")
story(s2.footer,"TRANG B",True)
pg=OxmlElement('w:pgNumType');pg.set(qn('w:start'),'7');s2._sectPr.insert_element_before(pg,'w:cols','w:docGrid')
p=d.add_paragraph("PHẦN B – KHỔ NGANG");p.alignment=WD_ALIGN_PARAGRAPH.RIGHT
d.add_paragraph("Kết luận ở phần B: α β Ω và nhiệt độ.")
d.save(Path("rust/desktop/tests/data/word-print.docx"))
