// The files a STEP assembly is made of, for ecs_occt.cpp: a STEP file can say that a part of it is
// in another file. Its name is taken only when it is that of a file in the folder of the one
// opened, alone or as a path that, read as text, leads there ("./a.stp", "b/../a.stp", the folder's
// whole path): then too only the name is used, never the path. Nothing else: no other folders,
// drives, addresses or links. Any other part is one that is missing, and the rest of the model opens.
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
#include <vector>

// Paths as text, without asking the system anything. `windows` says whose rules they follow; when
// in doubt a path is none.
struct EcsPath {
    // Without "." and "..", the first `root` of them being where the path starts: "" (Linux), "C:",
    // or "", server and share. A relative path has no root. No names at all: not a path to take.
    std::vector<std::u32string> names;
    size_t root = 0;

    // A folder that a ".." takes away again: one with an ordinary name, on every system.
    static bool ordinary(const std::u32string& name) {
        if (name.back() == U'.' || name.back() == U' ' || name.find_first_of(U"*?\"<>|") != std::u32string::npos) return false;
        for (const char32_t c : name)
            if (c < 0x20 || c == 0x7f) return false;
        // Not a device of Windows, which is one with any extension too.
        std::u32string device = name.substr(0, name.find(U'.'));
        device.erase(device.find_last_not_of(U' ') + 1);
        for (char32_t& c : device)
            if (c >= U'a' && c <= U'z') c -= U'a' - U'A';
        for (const char32_t* other : {U"CON", U"PRN", U"AUX", U"NUL", U"CONIN$", U"CONOUT$", U"CLOCK$"})
            if (device == other) return false;
        const std::u32string port = device.substr(0, 3);
        return !(device.size() == 4 && (port == U"COM" || port == U"LPT") && std::u32string(U"0123456789\u00b9\u00b2\u00b3").find(device[3]) != std::u32string::npos);
    }

    static EcsPath of(const std::u32string& text, bool windows) {
        const std::u32string slashes = windows ? U"/\\" : U"/", never = windows ? U":" : U":\\";
        const auto slash = [&](size_t i) { return i < text.size() && slashes.find(text[i]) != std::u32string::npos; };
        const auto letter = [](char32_t c) { return (c >= U'a' && c <= U'z') || (c >= U'A' && c <= U'Z'); };
        EcsPath p;
        size_t from = 0;
        if (windows && slash(0) && slash(1)) {
            p.names = {U""};
            p.root = 3;
            from = 2;
        } else if (windows && slash(2) && text[1] == U':' && letter(text[0])) {
            p.names = {text.substr(0, 2)};
            p.root = 1;
            from = 3;
        } else if (slash(0)) {
            // On Windows, the disk of who knows what.
            if (windows) return {};
            p.names = {U""};
            p.root = from = 1;
        }
        for (;;) {
            const size_t to = text.find_first_of(slashes, from);
            const bool last = to == std::u32string::npos;
            const std::u32string name = text.substr(from, last ? to : to - from);
            const bool dots = name == U"." || name == U"..";
            if (name.empty() || name.find_first_of(never) != std::u32string::npos) return {};
            // The last is a file; a server is not ".", nor "?" (Windows's own paths).
            if (dots && last) return {};
            if (p.names.size() < p.root && (dots || name == U"?")) return {};
            if (name == U"..") {
                if (p.names.size() <= p.root || !ordinary(p.names.back())) return {};
                p.names.pop_back();
            } else if (!dots) {
                p.names.push_back(name);
            }
            if (last) break;
            from = to + 1;
        }
        return p.names.size() > p.root ? p : EcsPath{};
    }

    // As the system compares names: on Windows without looking at the case.
    static bool same(const std::u32string& a, const std::u32string& b) {
#ifdef _WIN32
        return CompareStringOrdinal(std::filesystem::path(a).c_str(), -1, std::filesystem::path(b).c_str(), -1, TRUE) == CSTR_EQUAL;
#else
        return a == b;
#endif
    }

    // The name of the file `text` leads to, when that is in the folder of `opened`; "" otherwise.
    static std::u32string beside(const std::u32string& text, std::u32string opened, bool windows) {
        const EcsPath part = of(text, windows);
        if (part.names.empty()) return U"";
        if (part.root == 0) return part.names.size() == 1 ? part.names[0] : U"";
        // The file opened may have the prefix Windows wants for long paths.
        const std::u32string prefix = U"\\\\?\\", network = prefix + U"UNC\\";
        if (windows && opened.compare(0, network.size(), network) == 0) opened.replace(0, network.size(), U"\\\\");
        else if (windows && opened.compare(0, prefix.size(), prefix) == 0) opened.erase(0, prefix.size());
        const EcsPath here = of(opened, windows);
        if (here.root != part.root || here.names.size() != part.names.size()) return U"";
        for (size_t i = 0; i + 1 < here.names.size(); ++i)
            if (!same(here.names[i], part.names[i])) return U"";
        return part.names.back();
    }
};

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

#ifdef _WIN32
    static constexpr bool WINDOWS = true;
#else
    static constexpr bool WINDOWS = false;
#endif

    std::filesystem::path opened, folder;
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
    // The folder of the file `opened`.
    explicit EcsFolder(const std::filesystem::path& opened) : opened(opened), folder(opened.parent_path()) {
        if (folder.empty()) folder = ".";
    }

    // The file of the folder that `name` (UTF-8) is, as the folder has it; "" for anything else: a
    // name that is not one alone nor a path that leads there (`EcsPath`), a file that is not there,
    // a link, a device. The name is looked for in the list, not asked of the system, which would
    // follow it wherever it leads (a device's name on Windows is one in every folder).
    std::string find(const std::string& name) const {
        if (name.empty() || name == "." || name == "..") return "";
        try {
            std::filesystem::path alone = std::filesystem::u8path(name);
            if (name.find_first_of("/\\:") != std::string::npos) {
                // Texts that are not UTF-8 end here too, with an exception.
                alone = EcsPath::beside(alone.u32string(), opened.u32string(), WINDOWS);
                if (alone.empty()) return "";
            }
            if (!listed) list();
            const auto found = names.find(alone.native());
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
    explicit EcsStepLibrary(const std::filesystem::path& opened) : folder(opened) {}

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
