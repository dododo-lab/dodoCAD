package com.dodocad.app

import com.dodocad.app.viewmodel.ExportKind
import org.junit.Assert.assertEquals
import org.junit.Test

class ExportKindTest {
    @Test
    fun suggestedFileNameHasOneExtension() {
        assertEquals("application/pdf", ExportKind.Pdf.mime)
        assertEquals("Bracket_01.pdf", ExportKind.Pdf.fileName("Bracket_01"))
        assertEquals("Bracket_01.PDF", ExportKind.Pdf.fileName("Bracket_01.PDF"))
        assertEquals("a.pdf.dxf", ExportKind.Dxf.fileName("a.pdf"))
        assertEquals("새 도면.dodo.json", ExportKind.Document.fileName("새 도면"))
    }
}
