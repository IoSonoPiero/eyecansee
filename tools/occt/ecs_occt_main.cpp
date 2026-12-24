// eyecansee-occt-engine: EyeCanSee's CAD engine as a program of its own, started for one file and
// stopped by EyeCanSee when it takes too long or too much memory (#175; src/occt_engine.rs).
//   eyecansee-occt-engine <kind> <path>      kind: 0 STEP, 1 IGES, 2 BREP; path in UTF-8
// Its answer, on standard output:
//   eyecansee-occt-engine 1\n                         at once, before reading
//   ok <vertices> <triangles> <colours 0|1>\n         then, as they are in memory (little-endian):
//                                                     positions f32 x3 per vertex, indices u32 x3
//                                                     per triangle, colours u8 x3 per triangle if 1
//   error <why>\n                                     instead of ok: one line, in English
// On Windows it reads the file only after a line on standard input ("go"): EyeCanSee starts it, puts
// it in the job object that holds its memory and its life, then says so. By hand:
//   echo go | eyecansee-occt-engine.exe 0 part.step
// Exit code 0 with ok, 1 with error, 2 when started wrongly. Nothing on standard error: what
// Open CASCADE might print goes nowhere, the answer leaves through a copy of standard output.

#include "ecs_occt.cpp"

#include <atomic>
#include <cerrno>
#include <chrono>
#include <cstdio>
#include <thread>
#include <fcntl.h>
#ifdef _WIN32
#include <io.h>
#include <new.h>
#include <windows.h>
#else
#include <sys/resource.h>
#include <unistd.h>
#endif
#ifdef __GLIBC__
#include <malloc.h>
#endif

#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ != __ORDER_LITTLE_ENDIAN__
#error "the answer is written as it is in memory, which must be little-endian"
#endif

// The protocol's version, in the first line: EyeCanSee refuses an engine with another one.
static const int PROTOCOL = 1;
// The longest reason given, as the library's buffer was.
static const size_t WHY_MAX = 511;

// Where the answer goes: standard output, taken away from everything else.
static FILE* answer = nullptr;

// Standard output and error to the null device, and the answer to a copy of standard output, so
// that nothing Open CASCADE prints can get into the answer.
static void take_stdout() {
#ifdef _WIN32
    // Without dialogs: a crash ends the engine at once, it does not wait for a click until the
    // time is up.
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    _set_abort_behavior(0, _WRITE_ABORT_MSG | _CALL_REPORTFAULT);
    int out = _dup(1);
    int null = _open("NUL", _O_WRONLY);
    if (null >= 0) {
        _dup2(null, 1);
        _dup2(null, 2);
        _close(null);
    }
    if (out >= 0) {
        _setmode(out, _O_BINARY);
        answer = _fdopen(out, "wb");
    }
#else
    int out = dup(1);
    int null = open("/dev/null", O_WRONLY | O_CLOEXEC);
    if (null >= 0) {
        dup2(null, 1);
        dup2(null, 2);
        close(null);
    }
    if (out >= 0) {
        fcntl(out, F_SETFD, FD_CLOEXEC);
        answer = fdopen(out, "wb");
    }
#endif
    // Without a copy, the plain standard output (only nothing else should print).
    if (!answer) answer = stdout;
}

static bool put(const void* data, size_t bytes) {
    return bytes == 0 || std::fwrite(data, 1, bytes, answer) == bytes;
}

static int say_error(std::string why) {
    for (char& c : why)
        if (c == '\n' || c == '\r') c = ' ';
    if (why.size() > WHY_MAX) why.resize(WHY_MAX);
    std::fprintf(answer, "error %s\n", why.c_str());
    std::fflush(answer);
    return 1;
}

static int say_mesh(const EcsMesh& m) {
    const size_t vertices = m.pos.size() / 3, triangles = m.tris.size() / 3;
    std::fprintf(answer, "ok %zu %zu %d\n", vertices, triangles, m.coloured ? 1 : 0);
    bool sent = put(m.pos.data(), m.pos.size() * sizeof(float)) && put(m.tris.data(), m.tris.size() * sizeof(uint32_t));
    if (sent && m.coloured) sent = put(m.colors.data(), m.colors.size());
    // A reader that went away (EyeCanSee closed, or it stopped waiting): nothing to tell anyone.
    return std::fflush(answer) == 0 && sent ? 0 : 1;
}

// Memory as it is used, and no core dump (#175). glibc gives each thread that allocates at the
// same time its own arena, 64 MB of addresses reserved and mostly unused: with a thread for each
// processor they filled the memory cap EyeCanSee gives (RLIMIT_AS) with nothing, so that a model
// well under it was refused. Four arenas: on the models measured about as fast as one for each
// thread (one alone is much slower). A crash, which is how memory that runs out often ends, leaves no core dump of
// hundreds of MB on the disk (EyeCanSee also starts it so).
static void held() {
#ifdef __GLIBC__
    mallopt(M_ARENA_MAX, 4);
#endif
#ifndef _WIN32
    const rlimit none = {0, 0};
    setrlimit(RLIMIT_CORE, &none);
#endif
}

// An allocation that fails ends the engine there, saying so. Open CASCADE often goes on after one:
// it crashed, or answered "no surfaces in the file" for a model it had not finished reading, or
// gave a model without some of its surfaces (all seen under a low cap, #175).
static int no_memory(size_t) {
    static std::atomic_flag said = ATOMIC_FLAG_INIT;
    // Another thread is already saying it.
    while (said.test_and_set()) std::this_thread::sleep_for(std::chrono::seconds(1));
    say_error(OUT_OF_MEMORY);
    std::_Exit(1);
}

#ifdef __linux__
// What the engine's own code calls instead of the C library's functions (--wrap, in
// build-occt-linux.sh): Open CASCADE's, and those of C++, whose library is inside the engine.
extern "C" {
void* __real_malloc(size_t bytes);
void* __real_calloc(size_t items, size_t bytes);
void* __real_realloc(void* old, size_t bytes);
int __real_posix_memalign(void** to, size_t align, size_t bytes);

void* __wrap_malloc(size_t bytes) {
    void* p = __real_malloc(bytes);
    if (!p && bytes) no_memory(bytes);
    return p;
}

void* __wrap_calloc(size_t items, size_t bytes) {
    void* p = __real_calloc(items, bytes);
    if (!p && items && bytes) no_memory(bytes);
    return p;
}

void* __wrap_realloc(void* old, size_t bytes) {
    void* p = __real_realloc(old, bytes);
    if (!p && bytes) no_memory(bytes);
    return p;
}

int __wrap_posix_memalign(void** to, size_t align, size_t bytes) {
    const int why = __real_posix_memalign(to, align, bytes);
    if (why == ENOMEM && bytes) no_memory(bytes);
    return why;
}
}
#endif

static void watch_memory() {
#ifdef _WIN32
    _set_new_handler(no_memory);
    // For malloc too, which Open CASCADE takes its memory from.
    _set_new_mode(1);
#endif
}

// Whether EyeCanSee says to go on: at once on Linux, where the limits are there from the start; on
// Windows once the engine is in its job. False when EyeCanSee ended before it could: nothing
// would stop this engine.
static bool go() {
#ifdef _WIN32
    return std::getchar() != EOF;
#else
    return true;
#endif
}

static int run(int argc, const char* kind_arg, const char* path) {
    held();
    take_stdout();
    std::fprintf(answer, "eyecansee-occt-engine %d\n", PROTOCOL);
    std::fflush(answer);
    watch_memory();
    if (argc != 3 || !path || !*path) {
        say_error("the CAD engine was started without a file");
        return 2;
    }
    const std::string kind(kind_arg);
    if (kind != "0" && kind != "1" && kind != "2") {
        say_error("the CAD engine was started with an unknown kind of file");
        return 2;
    }
    if (!go()) return 2;
    // Not returning: a thread that did not start would be waited for when the engine ends.
    if (!EcsThreads::start()) {
        say_error(OUT_OF_MEMORY);
        std::_Exit(1);
    }
    EcsMesh m;
    const std::string why = ecs_occt_read(path, kind[0] - '0', m);
    return why.empty() ? say_mesh(m) : say_error(why);
}

#ifdef _WIN32
// The arguments as Windows has them (UTF-16), so that any path arrives whole; Open CASCADE takes
// paths in UTF-8.
static std::string utf8(const wchar_t* w) {
    if (!w) return std::string();
    const int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, nullptr, 0, nullptr, nullptr);
    if (n <= 0) return std::string();
    std::string s((size_t)n, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w, -1, &s[0], n, nullptr, nullptr);
    s.resize((size_t)n - 1);
    return s;
}

int wmain(int argc, wchar_t** argv) {
    const std::string kind = argc > 1 ? utf8(argv[1]) : std::string();
    const std::string path = argc > 2 ? utf8(argv[2]) : std::string();
    return run(argc, kind.c_str(), path.c_str());
}
#else
int main(int argc, char** argv) {
    return run(argc, argc > 1 ? argv[1] : "", argc > 2 ? argv[2] : "");
}
#endif
