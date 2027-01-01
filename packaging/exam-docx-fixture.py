"""Generate a wholly synthetic, complex Vietnamese DOCX and malformed twin.
Requires python-docx only for regeneration; test fixtures are checked in.
No actual examination or personal data is used.
"""
from pathlib import Path
from zipfile import ZipFile
from docx import Document
from docx.enum.section import WD_SECTION
from docx.enum.table import WD_TABLE_ALIGNMENT
from docx.oxml import OxmlElement, parse_xml
from docx.oxml.ns import qn
from docx.shared import Cm, Pt

OUT=Path(__file__).resolve().parents[1]/"rust/desktop/tests/data"
OUT.mkdir(parents=True,exist_ok=True)
doc=Document()
normal=doc.styles["Normal"]
normal.font.name="Times New Roman"; normal.font.size=Pt(12)
normal.paragraph_format.space_after=Pt(4)
def margins(section):
    section.page_width=Cm(21);section.page_height=Cm(29.7)
    section.top_margin=section.bottom_margin=Cm(2)
    section.left_margin=Cm(2.3);section.right_margin=Cm(2)
def field(paragraph, value):
    f=OxmlElement("w:fldSimple");f.set(qn("w:instr"),"PAGE")
    r=OxmlElement("w:r");t=OxmlElement("w:t");t.text=str(value)
    r.append(t);f.append(r);paragraph._p.append(f)
def footer(part, prefix):
    p=part.paragraphs[0];p.text=prefix
    field(p,1)
first=doc.sections[0]
margins(first);first.header.paragraphs[0].text="PHỤ LỤC MÔ PHỎNG – PHẦN A"
footer(first.footer,"Trang ")
doc.add_heading("BÀI THỰC HÀNH VẬT LÍ – MẪU TỔNG HỢP",0)
doc.add_paragraph("Tài liệu kiểm thử giả lập, không phải đề thi thật.")
doc.add_paragraph("Bài 1. Một vật dịch chuyển đều trên mặt phẳng.")
doc.add_paragraph("Mục tiêu: đọc số liệu và xác định đại lượng vật lí.")
doc.add_page_break()
doc.add_heading("Bài 2. Bảng đo minh họa",1)
table=doc.add_table(rows=3,cols=3)
table.alignment=WD_TABLE_ALIGNMENT.CENTER;table.style="Table Grid"
table.cell(0,0).merge(table.cell(0,2)).text="BẢNG THỬ NGHIỆM"
table.cell(1,0).text="Lần đo"
table.cell(1,1).text="Quãng đường (m)"
table.cell(1,2).text="Thời gian (s)"
table.cell(2,0).text="1";table.cell(2,1).text="2,4";table.cell(2,2).text="0,8"
# Put an anchored inline text box inside the merged cell. A second table
# INSIDE the box must not be indexed as a second ordinary body table.
box_content='''<w:txbxContent>
    <w:p><w:r><w:t>GHI CHÚ HỘP VĂN BẢN MÔ PHỎNG</w:t></w:r></w:p>
    <w:tbl><w:tblPr><w:tblW w:w="1800" w:type="dxa"/></w:tblPr>
    <w:tblGrid><w:gridCol w:w="1800"/></w:tblGrid>
    <w:tr><w:tc><w:tcPr><w:tcW w:w="1800" w:type="dxa"/></w:tcPr>
    <w:p><w:r><w:t>BẢNG BÊN TRONG HỘP</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
    <w:p><w:r><w:t>KẾT THÚC HỘP</w:t></w:r></w:p>
    </w:txbxContent>'''
markup=f'''<mc:AlternateContent
 xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"
 xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
 xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
 xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"
 xmlns:v="urn:schemas-microsoft-com:vml">
 <mc:Choice Requires="wps">
 <w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">
 <wp:extent cx="4200000" cy="1100000"/><wp:docPr id="151" name="Synthetic text box"/>
 <wp:cNvGraphicFramePr/><a:graphic>
 <a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
 <wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr>
 <a:xfrm><a:off x="0" y="0"/><a:ext cx="4200000" cy="1100000"/></a:xfrm>
 <a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/>
 <a:ln><a:solidFill><a:srgbClr val="555555"/></a:solidFill></a:ln>
 </wps:spPr><wps:txbx>{box_content}</wps:txbx><wps:bodyPr wrap="square"/></wps:wsp>
 </a:graphicData></a:graphic></wp:inline></w:drawing>
 </mc:Choice><mc:Fallback><w:pict><v:rect id="SyntheticBox" style="width:330pt;height:86pt" filled="f">
 <v:textbox>{box_content}</v:textbox></v:rect></w:pict></mc:Fallback>
 </mc:AlternateContent>'''
p=table.cell(0,0).add_paragraph()
p.add_run()._r.append(parse_xml(markup))
table.cell(0,0).add_paragraph("DÒNG Ô BẢNG SAU HỘP")
doc.add_paragraph("DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN")
eq=doc.add_paragraph()
eq._p.append(parse_xml('''<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
<m:r><m:t>v=</m:t></m:r><m:f><m:num><m:r><m:t>s</m:t></m:r></m:num>
<m:den><m:r><m:t>t</m:t></m:r></m:den></m:f></m:oMath>'''))
doc.add_paragraph("Tính vận tốc trung bình từ hai đại lượng đã cho.")
second=doc.add_section(WD_SECTION.NEW_PAGE)
margins(second);second.different_first_page_header_footer=True
second.header.is_linked_to_previous=False
second.header.paragraphs[0].text="PHẦN B – ĐẦU TRANG THƯỜNG"
second.first_page_header.is_linked_to_previous=False
second.first_page_header.paragraphs[0].text="PHẦN B – ĐẦU TRANG ĐẦU RIÊNG"
second.footer.is_linked_to_previous=False
footer(second.footer,"Phần B · Trang ")
second.first_page_footer.is_linked_to_previous=False
footer(second.first_page_footer,"Phần B · Trang đầu ")
page_num=OxmlElement("w:pgNumType");page_num.set(qn("w:start"),"1")
second._sectPr.insert_element_before(page_num,"w:cols","w:formProt","w:vAlign","w:noEndnote","w:titlePg","w:textDirection","w:bidi","w:rtlGutter","w:docGrid")
doc.add_heading("Phần B. Kết luận mô phỏng",1)
doc.add_paragraph("NỘI DUNG PHẦN SAU: ĐẦU TRANG RIÊNG VÀ SỐ TRANG 1")
doc.add_paragraph("Đây là đoạn cuối của bộ dữ liệu thử tổng hợp.")
valid=OUT/"exam-synthetic.docx";bad=OUT/"exam-synthetic-malformed.docx"
doc.save(valid)
with ZipFile(valid) as a, ZipFile(bad,"w") as b:
    for info in a.infolist():
        data=a.read(info.filename)
        if info.filename=="word/document.xml":
            assert b"</w:txbxContent>" in data
            data=data.replace(b"</w:txbxContent>",b"",1)
        b.writestr(info,data)
print(valid, bad)
