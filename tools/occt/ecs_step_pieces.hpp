// The files a STEP assembly is made of, for ecs_occt.cpp: a STEP file can say that a part of it is
// in another file. Its name is taken only when it is that of a file in the folder of the one
// opened, and nothing else: no folders, drives, addresses or links. Any other part is one that is
// missing, and the rest of the model opens.
//
// Open CASCADE looks for these files in two places: STEPConstruct_ExternRefs::FileName asks
// the system whether a name exists, before anybody can see which name it is; then
// STEPCAFControl_Reader opens it, with a new session of its own. Both take the names from
// the entities just read. So the names are settled there, in the one function that reads every STEP
// file, the one opened and its parts, and the parts of these: the library of the "STEP" controller.

#include <Interface_InterfaceModel.hxx>
#include <STEPCAFControl_Controller.hxx>
#include <StepBasic_Document.hxx>
#include <StepBasic_ExternalIdentificationAssignment.hxx>
#include <StepBasic_ExternalSource.hxx>
#include <StepBasic_SourceItem.hxx>
#include <StepData_SelectNamed.hxx>
#include <StepSelect_WorkLibrary.hxx>
#include <TCollection_HAsciiString.hxx>

#include <filesystem>
#include <set>
#include <string>
#include <system_error>

// The files in one folder, by the names a model can give them.
class EcsFolder {
    using Name = std::filesystem::path::string_type;

    // As the system compares names: on Windows without looking at the case.
    struct Less {
        bool operator()(const Name& a, const Name& b) const {
#ifdef _WIN32
            return CompareStringOrdinal(a.c_str(), -1, b.c_str(), -1, TRUE) == CSTR_LESS_THAN;
#else
            return a < b;
#endif
        }
    };

    std::filesystem::path folder;
    // Listed the first time a name is asked for: most models have no parts elsewhere.
    mutable std::set<Name, Less> names;
    mutable bool listed = false;

    void list() const {
        listed = true;
        std::error_code e;
        const std::filesystem::directory_iterator end;
        for (std::filesystem::directory_iterator f(folder, e); !e && f != end; f.increment(e)) names.insert(f->path().filename().native());
    }

public:
    explicit EcsFolder(const std::filesystem::path& of) : folder(of.empty() ? "." : of) {}

    // The file of the folder called `name` (UTF-8), as the folder has it; "" for anything else: a
    // name that is not one alone, a file that is not there, a link, a device. The name is looked
    // for in the list, not asked of the system, which would follow it wherever it leads (a
    // device's name on Windows is one in every folder).
    std::string find(const std::string& name) const {
        if (name.empty() || name == "." || name == ".." || name.find_first_of("/\\:") != std::string::npos) return "";
        try {
            if (!listed) list();
            const auto found = names.find(std::filesystem::u8path(name).native());
            if (found == names.end()) return "";
            // The file itself, not what a link points to.
            if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(folder / *found))) return "";
            return std::filesystem::path(*found).u8string();
        } catch (const std::exception&) {
            // Not a text the system can have as a name.
            return "";
        }
    }

    std::string path(const std::string& name) const { return (folder / std::filesystem::u8path(name)).u8string(); }
};

// Reads every STEP file: the one opened, then the parts of the assembly that `EcsFolder` finds.
class EcsStepLibrary : public StepSelect_WorkLibrary {
    EcsFolder folder;
    // The files read, by name. A part comes here once (the reader keeps it by its name), so again
    // is a file that has itself among its parts: not read, or it would never end.
    mutable std::set<std::string> read;

    occ::handle<TCollection_HAsciiString> settled(const occ::handle<TCollection_HAsciiString>& name) const {
        if (name.IsNull()) return name;
        return new TCollection_HAsciiString(folder.find(name->ToCString()).c_str());
    }

    // Everywhere STEPConstruct_ExternRefs::FileName can take a name from.
    void settle(const occ::handle<Interface_InterfaceModel>& model) const {
        for (int i = 1; i <= model->NbEntities(); ++i) {
            const occ::handle<Standard_Transient> entity = model->Value(i);
            if (const auto document = occ::down_cast<StepBasic_Document>(entity); !document.IsNull()) {
                document->SetId(settled(document->Id()));
                document->SetName(settled(document->Name()));
            } else if (const auto given = occ::down_cast<StepBasic_ExternalIdentificationAssignment>(entity); !given.IsNull()) {
                given->SetAssignedId(settled(given->AssignedId()));
            } else if (const auto source = occ::down_cast<StepBasic_ExternalSource>(entity); !source.IsNull()) {
                const auto id = occ::down_cast<StepData_SelectNamed>(source->SourceId().Value());
                if (!id.IsNull() && id->String()) id->SetString(folder.find(id->String()).c_str());
            }
        }
    }

public:
    explicit EcsStepLibrary(const std::filesystem::path& opened) : folder(opened.parent_path()) {}

    int ReadFile(const char* const name, occ::handle<Interface_InterfaceModel>& model, const occ::handle<Interface_Protocol>& protocol) const override {
        const std::string path(name);
        const std::string last = path.substr(path.find_last_of("/\\") + 1);
        // The first is the file opened, wherever it is and whatever it is.
        const bool opened = read.empty();
        const std::string file = opened ? last : folder.find(last);
        if (file.empty() || !read.insert(file).second) return -1;
        // A part not by `name`, which Open CASCADE made by itself: from a file on a network folder
        // or with a long path it can be one in the engine's own folder.
        const int status = StepSelect_WorkLibrary::ReadFile(opened ? name : folder.path(file).c_str(), model, protocol);
        if (status == 0) settle(model);
        return status;
    }
};

// The "STEP" controller, whose library every session takes, with `EcsStepLibrary` in it.
class EcsStepController : public STEPCAFControl_Controller {
    DEFINE_STANDARD_RTTI_INLINE(EcsStepController, STEPCAFControl_Controller)

    explicit EcsStepController(const std::filesystem::path& opened) { myAdaptorLibrary = new EcsStepLibrary(opened); }

public:
    // Before the first reader, for the file it will open. False when it did not take its place.
    static bool use(const char* opened) {
        // Open CASCADE's own first: recorded after ours, it would be left out, as one it derives
        // from.
        STEPCAFControl_Controller::Init();
        const occ::handle<XSControl_Controller> ours = new EcsStepController(std::filesystem::u8path(opened));
        ours->AutoRecord();
        return XSControl_Controller::Recorded("STEP") == ours;
    }
};
