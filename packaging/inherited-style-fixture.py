"""Synthetic DOCX exercising paragraph/character style inheritance."""
from pathlib import Path
from docx import Document
from docx.shared import Pt,Cm,RGBColor
from docx.enum.style import WD_STYLE_TYPE
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement
from docx.oxml.ns import qn

out=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/inherited-style.docx"
d=Document()
s=d.sections[0];s.page_width=Cm(10.5);s.page_height=Cm(14.8)
s.top_margin=s.bottom_margin=s.left_margin=s.right_margin=Cm(1)
styles=d.styles
normal=styles["Normal"]
normal.font.name="Arial";normal.font.size=Pt(11)
normal.paragraph_format.space_after=Pt(3)
base=styles.add_style("DTBase",WD_STYLE_TYPE.PARAGRAPH);base.base_style=normal
base.font.name="Arial";base.font.size=Pt(18);base.font.bold=True;base.font.color.rgb=RGBColor(0,83,190)
base.paragraph_format.alignment=WD_ALIGN_PARAGRAPH.CENTER;base.paragraph_format.space_before=Pt(6);base.paragraph_format.line_spacing=1.15
derived=styles.add_style("DTDerived",WD_STYLE_TYPE.PARAGRAPH);derived.base_style=base
derived.font.italic=True;derived.paragraph_format.space_after=Pt(12)
cbase=styles.add_style("DTCharBase",WD_STYLE_TYPE.CHARACTER);cbase.base_style=styles["Default Paragraph Font"];cbase.font.bold=True;cbase.font.size=Pt(15);cbase.font.color.rgb=RGBColor(192,0,0)
char=styles.add_style("DTCharDerived",WD_STYLE_TYPE.CHARACTER);char.base_style=cbase;char.font.italic=True
p=d.add_paragraph(style=derived);p.paragraph_format.space_after=Pt(5)
p.add_run("KẾ THỪA XANH. ")
p.add_run("STYLE KÝ TỰ. ",style=char)
r=p.add_run("TRỰC TIẾP TẮT.");r.bold=False;r.italic=False;r.underline=False;r.font.name="Arial";r.font.size=Pt(12);r.font.color.rgb=RGBColor(0,0,0)
p2=d.add_paragraph(style=derived)
p2.add_run("Đo dòng kế thừa: " + "Vật lí đo thời gian và quãng đường. "*32)
h=s.header.paragraphs[0];h.style=base;h.add_run("Đầu trang kế thừa")
d.add_paragraph("GIỮ NGUYÊN PHẦN CUỐI",style=normal)
d.save(out);print(out)
