"""Synthetic table fixture; no user documents or data."""
from pathlib import Path
from docx import Document
from docx.shared import Inches,Pt,RGBColor
from docx.oxml import OxmlElement
from docx.oxml.ns import qn

d=Document()
d.sections[0].header.paragraphs[0].text="ĐẦU TRANG MẪU"
d.sections[0].footer.paragraphs[0].text="CHÂN TRANG MẪU"
d.add_paragraph("BẢNG SỐ LIỆU GIẢ LẬP")
t=d.add_table(rows=2,cols=2)
t.style="Table Grid"
t.autofit=False
for c,width in zip(t.columns,[Inches(1.8),Inches(2.2)]):
    c.width=width
for i,row in enumerate(t.rows):
    for j,cell in enumerate(row.cells):
        cell.width=[Inches(1.8),Inches(2.2)][j]
        p=cell.paragraphs[0]
        p.paragraph_format.space_after=Pt(3)
        run=p.add_run([["Đại lượng","Đơn vị"],["Quãng đường","m"]][i][j])
        run.bold=i==0
        run.font.size=Pt(12)
        run.font.color.rgb=RGBColor.from_string("103050")
        shd=OxmlElement("w:shd");shd.set(qn("w:fill"),"E9F0F7")
        cell._tc.get_or_add_tcPr().append(shd)
d.add_paragraph("ĐOẠN SAU BẢNG PHẢI GIỮ NGUYÊN")
t2=d.add_table(rows=2,cols=2)
t2.cell(0,0).merge(t2.cell(0,1)).text="BẢNG GỘP GIỮ NGUYÊN"
t2.cell(1,0).text="Ô trái"
t2.cell(1,1).text="Ô phải"
t2.cell(1,1).add_table(rows=1,cols=1).cell(0,0).text="Bảng lồng"
d.add_paragraph("KẾT THÚC")
out=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/ordinary-table.docx"
d.save(out)
print(out)
