// EyeCanSee's CAD engine: Open CASCADE Technology (LGPL 2.1 with the OCCT exception) reading a
// STEP, IGES or BREP file and giving its surfaces as triangles, placed as in the assembly, with the
// colour of each triangle. The heart of the program eyecansee-occt-engine (ecs_occt_main.cpp),
// built by tools/build-occt-linux.sh and tools/build-occt-windows.ps1 and downloaded when needed
// (src/component.rs). Up to 8.0.2-1 this was a library loaded inside EyeCanSee (#175).

#include <BinTools.hxx>
#include <BRepBndLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <IGESCAFControl_Reader.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <RWMesh_FaceIterator.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <Standard_Version.hxx>
#include <TDocStd_Document.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <XCAFPrs_DocumentExplorer.hxx>

#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <new>
#include <string>
#include <vector>

// What ecs_occt_read gives: 3 floats per vertex, 3 indices per triangle into them, 3 sRGB
// bytes per triangle (meant only when `coloured`).
struct EcsMesh {
    std::vector<float> pos;
    std::vector<uint32_t> tris;
    std::vector<uint8_t> colors;
    bool coloured = false;
};

enum Kind { STEP = 0, IGES = 1, BREP = 2 };

// The out of memory error: the same text for OCCT's allocator and for C++'s.
static const char* const OUT_OF_MEMORY = "out of memory";

// The file into an XCAF document: shapes, assembly placements and colours.
static Handle(TDocStd_Document) load(const char* path, int kind, std::string& error) {
    Handle(TDocStd_Document) doc;
    XCAFApp_Application::GetApplication()->NewDocument("BinXCAF", doc);
    if (kind == STEP) {
        STEPCAFControl_Reader reader;
        reader.SetColorMode(true);
        reader.SetNameMode(false);
        reader.SetLayerMode(false);
        if (reader.ReadFile(path) != IFSelect_RetDone) {
            error = "not a STEP file, or damaged";
            return nullptr;
        }
        if (!reader.Transfer(doc)) {
            error = "nothing could be read from the STEP file";
            return nullptr;
        }
    } else if (kind == IGES) {
        IGESCAFControl_Reader reader;
        reader.SetColorMode(true);
        reader.SetNameMode(false);
        reader.SetLayerMode(false);
        if (reader.ReadFile(path) != IFSelect_RetDone) {
            error = "not an IGES file, or damaged";
            return nullptr;
        }
        if (!reader.Transfer(doc)) {
            error = "nothing could be read from the IGES file";
            return nullptr;
        }
    } else {
        TopoDS_Shape shape;
        BRep_Builder builder;
        // The text format, else the binary one ("Open CASCADE Topology V4" in binary).
        if (!BRepTools::Read(shape, path, builder) || shape.IsNull()) {
            shape.Nullify();
            if (!BinTools::Read(shape, path) || shape.IsNull()) {
                error = "not a BREP file, or damaged";
                return nullptr;
            }
        }
        // Without faces nothing would be drawn; a lone edge running to infinity (OCCT's tests)
        // made the document's handling of the shape endless.
        if (!TopExp_Explorer(shape, TopAbs_FACE).More()) {
            error = "no surfaces in the file";
            return nullptr;
        }
        XCAFDoc_DocumentTool::ShapeTool(doc->Main())->AddShape(shape);
    }
    return doc;
}

// Triangles for every surface, fine enough for the size of the whole model.
static bool mesh(const Handle(TDocStd_Document)& doc, std::string& error) {
    NCollection_Sequence<TDF_Label> roots;
    XCAFDoc_DocumentTool::ShapeTool(doc->Main())->GetFreeShapes(roots);
    TopoDS_Compound all;
    BRep_Builder builder;
    builder.MakeCompound(all);
    // Only the faces: loose edges and points are not drawn, and one running to infinity
    // (seen in a BREP of OCCT's tests) made the box, and the meshing, endless.
    for (const TDF_Label& label : roots) {
        TopoDS_Shape shape = XCAFDoc_ShapeTool::GetShape(label);
        if (shape.IsNull()) continue;
        for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) builder.Add(all, f.Current());
    }
    Bnd_Box box;
    BRepBndLib::Add(all, box);
    if (box.IsVoid() || box.IsOpen() || box.SquareExtent() > 1e30) {
        error = "no surfaces in the file";
        return false;
    }
    const double diag = std::sqrt(box.SquareExtent());
    // About 1/2000 of the model: smooth on screen, not too many triangles.
    BRepMesh_IncrementalMesh(all, diag * 5e-4, false, 0.35, true);
    return true;
}

// The surfaces of the model as triangles, placed as in the assembly.
static std::string collect(const Handle(TDocStd_Document)& doc, EcsMesh& out) {
    for (XCAFPrs_DocumentExplorer parts(doc, XCAFPrs_DocumentExplorerFlags_OnlyLeafNodes); parts.More(); parts.Next()) {
        const XCAFPrs_DocumentNode& node = parts.Current();
        for (RWMesh_FaceIterator face(node.RefLabel, node.Location, true, node.Style); face.More(); face.Next()) {
            if (face.IsEmpty()) continue;
            const size_t base = out.pos.size() / 3;
            if (base + face.NbNodes() > UINT32_MAX / 2) return "too many triangles";
            for (int n = face.NodeLower(); n <= face.NodeUpper(); ++n) {
                gp_Pnt p = face.NodeTransformed(n);
                out.pos.push_back((float)p.X());
                out.pos.push_back((float)p.Y());
                out.pos.push_back((float)p.Z());
            }
            uint8_t rgb[3] = {200, 205, 214};
            if (face.HasFaceColor()) {
                out.coloured = true;
                double r, g, b;
                face.FaceColor().GetRGB().Values(r, g, b, Quantity_TOC_sRGB);
                rgb[0] = (uint8_t)std::lround(r * 255.0);
                rgb[1] = (uint8_t)std::lround(g * 255.0);
                rgb[2] = (uint8_t)std::lround(b * 255.0);
            }
            for (int t = face.ElemLower(); t <= face.ElemUpper(); ++t) {
                Poly_Triangle tri = face.TriangleOriented(t);
                for (int k = 1; k <= 3; ++k) out.tris.push_back((uint32_t)(base + tri.Value(k) - face.NodeLower()));
                out.colors.insert(out.colors.end(), rgb, rgb + 3);
            }
        }
    }
    if (out.tris.size() / 3 > UINT32_MAX / 2) return "too many triangles";
    if (out.tris.empty()) return "no surfaces in the file";
    return "";
}

// kind: 0 STEP, 1 IGES, 2 BREP. Returns "" when read into `out`, otherwise why not (in English,
// shown by EyeCanSee as it is).
static std::string ecs_occt_read(const char* path, int kind, EcsMesh& out) {
    std::string error;
    try {
        // No messages: the engine's output is only its answer.
        Message::DefaultMessenger()->RemovePrinters(STANDARD_TYPE(Message_Printer));
        Handle(TDocStd_Document) doc = load(path, kind, error);
        if (doc.IsNull() || !mesh(doc, error)) return error;
        return collect(doc, out);
    } catch (const Standard_OutOfMemory&) {
        return OUT_OF_MEMORY;
    } catch (const Standard_Failure& e) {
        return std::string("CAD engine: ") + e.what();
    } catch (const std::bad_alloc&) {
        return OUT_OF_MEMORY;
    } catch (const std::exception& e) {
        return std::string("CAD engine: ") + e.what();
    } catch (...) {
        return "CAD engine: unknown error";
    }
}
