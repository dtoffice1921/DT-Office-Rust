"""Create a synthetic DOCX with ordinary blank paragraphs and cells."""
from pathlib import Path
from docx import Document
from docx.shared import Inches,Pt
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement
from docx.oxml.ns import qn

def mark(p):
    p.alignment=WD_ALIGN_PARAGRAPH.CENTER
    p.paragraph_format.space_before=Pt(3)
    rpr=OxmlElement("w:rPr")
    rpr.append(OxmlElement("w:b"))
    color=OxmlElement("w:color");color.set(qn("w:val"),"103050");rpr.append(color)
    p._p.get_or_add_pPr().append(rpr)

d=Document()
d.add_paragraph("ĐOẠN TRƯỚC")
p=d.add_paragraph();p._p.set(qn("w14:paraId"),"12345678")
p=d.add_paragraph();mark(p)
p=d.add_paragraph();r=p.add_run();r.italic=True;r.font.size=Pt(14)
t=d.add_table(rows=2,cols=2);t.style="Table Grid";t.autofit=False
for col in t.columns:col.width=Inches(2)
for row in t.rows:
    for cell in row.cells:cell.width=Inches(2)
t.cell(0,0).paragraphs[0]._p.set(qn("w14:paraId"),"ABCDEF12")
mark(t.cell(0,1).paragraphs[0])
r=t.cell(1,0).paragraphs[0].add_run();r.bold=True
t.cell(1,1).text="GIỮ NGUYÊN Ô"
d.add_paragraph("ĐOẠN SAU")
m=d.add_table(rows=2,cols=2)
m.cell(0,0).merge(m.cell(1,0)).text="Ô GỘP DỌC"
m.cell(0,1).text="A";m.cell(1,1).text="B"
d.sections[0].header.paragraphs[0].alignment=WD_ALIGN_PARAGRAPH.CENTER
d.sections[0].footer.paragraphs[0].text="CHÂN TRANG NGUYÊN"
out=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/empty-paragraphs.docx"
d.save(out)
print(out)
