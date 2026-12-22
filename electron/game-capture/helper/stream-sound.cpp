// A screen share's sound on Windows (electron/processSound.js runs it; see Screen sharing in
// docs/desktop-and-site.md), through Windows' own per-process loopback (WASAPI process loopback,
// as Discord and OBS's application audio capture do), so the stream never carries Voicaw's own
// sound (the call's voices), whatever Chromium does with its system loopback:
//
//   voicaw-capture.exe --sound window --hwnd <window>
//       only the sound of the program owning <window> (and the processes it started)
//   voicaw-capture.exe --sound screen --pid <app pid>
//       every program's sound but the app's (<app pid> and the processes it started: Electron's
//       audio service plays all of the app's sound)
//
// Writes the sound on stdout as raw 48 kHz stereo 16-bit little-endian PCM, as it comes; when
// nothing plays for a while, silence, so the stream's sound keeps time. Says how it went on
// stderr, one JSON object per line: {"event":"started"} once recording, {"event":"error","code",
// "message"} then exits. Stops when its stdin closes or reads "stop", or when stdout closes.

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <objbase.h>
#include <mmreg.h>
#include <audioclient.h>
#include <mmdeviceapi.h>
#include <fcntl.h>
#include <io.h>

#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <thread>
#include <vector>

#include "stream-sound.h"

namespace {

// audioclientactivationparams.h's declarations (Windows 10 2004+), our own copy: not every
// MinGW-w64 has the header.
enum SoundLoopbackMode { LOOPBACK_INCLUDE_TREE = 0, LOOPBACK_EXCLUDE_TREE = 1 };
struct SoundLoopbackParams {
    DWORD TargetProcessId;
    SoundLoopbackMode ProcessLoopbackMode;
};
enum SoundActivationType { ACTIVATION_DEFAULT = 0, ACTIVATION_PROCESS_LOOPBACK = 1 };
struct SoundActivationParams {
    SoundActivationType ActivationType;
    SoundLoopbackParams ProcessLoopbackParams;
};
const wchar_t PROCESS_LOOPBACK_DEVICE[] = L"VAD\\Process_Loopback";

// The interfaces' ids, spelled out (no uuid library or __uuidof needed).
const IID IID_Unknown = { 0x00000000, 0x0000, 0x0000, { 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46 } };
const IID IID_AgileObject = { 0x94ea2b94, 0xe9cc, 0x49e0, { 0xc0, 0xff, 0xee, 0x64, 0xca, 0x8f, 0x5b, 0x90 } };
const IID IID_CompletionHandler = { 0x41d949ab, 0x9862, 0x444a, { 0x80, 0xf6, 0xc2, 0x61, 0x33, 0x4d, 0xa5, 0xeb } };
const IID IID_AudioClient = { 0x1cb9ad4c, 0xdbfa, 0x4c32, { 0xb1, 0x78, 0xc2, 0xf5, 0x68, 0xa7, 0x03, 0xb2 } };
const IID IID_AudioCaptureClient = { 0xc8adbd64, 0xe71e, 0x48a0, { 0xa4, 0xde, 0x18, 0x5c, 0x39, 0x5c, 0xd3, 0x17 } };

using ActivateFn = HRESULT(WINAPI *)(LPCWSTR, REFIID, PROPVARIANT *, IActivateAudioInterfaceCompletionHandler *,
    IActivateAudioInterfaceAsyncOperation **);

constexpr DWORD SAMPLE_RATE = 48000;
constexpr WORD CHANNELS = 2;
constexpr WORD BYTES_PER_FRAME = CHANNELS * 2;
// Nothing came for this long: silence in its place, up to now less this much (late packets).
constexpr int QUIET_MS = 60;
constexpr int SLACK_MS = 20;

std::atomic<bool> stopping{ false };

void report(const std::string &line)
{
    fwrite(line.data(), 1, line.size(), stderr);
    fputc('\n', stderr);
    fflush(stderr);
}

int fail(const char *code, const char *message, HRESULT hr = S_OK)
{
    char text[512];
    if (hr != S_OK) snprintf(text, sizeof(text), "%s (0x%08lx)", message, static_cast<unsigned long>(hr));
    else snprintf(text, sizeof(text), "%s", message);
    report(std::string("{\"event\":\"error\",\"code\":\"") + code + "\",\"message\":\"" + text + "\"}");
    return 1;
}

// ActivateAudioInterfaceAsync's callback: says the activation is done. Agile, as it must be.
class Activated : public IActivateAudioInterfaceCompletionHandler {
public:
    HANDLE done = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    ~Activated() { CloseHandle(done); }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void **out) override
    {
        if (IsEqualIID(riid, IID_Unknown) || IsEqualIID(riid, IID_CompletionHandler) || IsEqualIID(riid, IID_AgileObject)) {
            *out = static_cast<IActivateAudioInterfaceCompletionHandler *>(this);
            AddRef();
            return S_OK;
        }
        *out = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++refs; }
    ULONG STDMETHODCALLTYPE Release() override { return --refs; } // lives on run_sound's stack
    HRESULT STDMETHODCALLTYPE ActivateCompleted(IActivateAudioInterfaceAsyncOperation *) override
    {
        SetEvent(done);
        return S_OK;
    }

private:
    std::atomic<ULONG> refs{ 1 };
};

template <typename T> void release(T *&p)
{
    if (p) p->Release();
    p = nullptr;
}

bool write_out(const void *data, size_t size)
{
    if (!size) return true;
    if (fwrite(data, 1, size, stdout) != size) return false;
    return fflush(stdout) == 0;
}

// Watches stdin: "stop" or its closing (the app gone) ends the recording.
void watch_stdin()
{
    char line[64];
    while (fgets(line, sizeof(line), stdin)) {
        if (!strncmp(line, "stop", 4)) break;
    }
    stopping = true;
}

} // namespace

int run_sound(const wchar_t *mode, unsigned long long hwnd, unsigned long pid)
{
    _setmode(_fileno(stdout), _O_BINARY);
    DWORD target = 0;
    SoundLoopbackMode loopback;
    if (mode && !wcscmp(mode, L"window") && hwnd) {
        GetWindowThreadProcessId(reinterpret_cast<HWND>(static_cast<uintptr_t>(hwnd)), &target);
        if (!target) return fail("no_window", "That window is gone");
        loopback = LOOPBACK_INCLUDE_TREE;
    } else if (mode && !wcscmp(mode, L"screen") && pid) {
        target = static_cast<DWORD>(pid);
        loopback = LOOPBACK_EXCLUDE_TREE;
    } else {
        return fail("bad_arguments", "voicaw-capture --sound window --hwnd | --sound screen --pid");
    }

    if (FAILED(CoInitializeEx(nullptr, COINIT_MULTITHREADED))) return fail("com_failed", "COM wouldn't start");
    HMODULE mmdevapi = LoadLibraryW(L"Mmdevapi.dll");
    auto activate = mmdevapi ? reinterpret_cast<ActivateFn>(reinterpret_cast<void *>(GetProcAddress(mmdevapi, "ActivateAudioInterfaceAsync"))) : nullptr;
    if (!activate) return fail("unsupported", "This Windows has no per-process sound capture");

    SoundActivationParams params = {};
    params.ActivationType = ACTIVATION_PROCESS_LOOPBACK;
    params.ProcessLoopbackParams.TargetProcessId = target;
    params.ProcessLoopbackParams.ProcessLoopbackMode = loopback;
    PROPVARIANT variant;
    PropVariantInit(&variant);
    variant.vt = VT_BLOB;
    variant.blob.cbSize = sizeof(params);
    variant.blob.pBlobData = reinterpret_cast<BYTE *>(&params);

    Activated handler;
    IActivateAudioInterfaceAsyncOperation *operation = nullptr;
    HRESULT hr = activate(PROCESS_LOOPBACK_DEVICE, IID_AudioClient, &variant, &handler, &operation);
    if (FAILED(hr)) return fail("unsupported", "Per-process sound capture wouldn't start", hr);
    if (WaitForSingleObject(handler.done, 10000) != WAIT_OBJECT_0) return fail("unsupported", "Per-process sound capture didn't start");
    HRESULT activated = E_FAIL;
    IUnknown *unknown = nullptr;
    hr = operation->GetActivateResult(&activated, &unknown);
    release(operation);
    if (FAILED(hr) || FAILED(activated) || !unknown) return fail("unsupported", "Per-process sound capture was refused", FAILED(hr) ? hr : activated);
    IAudioClient *client = nullptr;
    hr = unknown->QueryInterface(IID_AudioClient, reinterpret_cast<void **>(&client));
    release(unknown);
    if (FAILED(hr)) return fail("unsupported", "No audio client", hr);

    WAVEFORMATEX format = {};
    format.wFormatTag = WAVE_FORMAT_PCM;
    format.nChannels = CHANNELS;
    format.nSamplesPerSec = SAMPLE_RATE;
    format.wBitsPerSample = 16;
    format.nBlockAlign = BYTES_PER_FRAME;
    format.nAvgBytesPerSec = SAMPLE_RATE * BYTES_PER_FRAME;
    hr = client->Initialize(AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        200000, 0, &format, nullptr); // a 20 ms buffer
    if (FAILED(hr)) return fail("init_failed", "The sound capture wouldn't open", hr);
    HANDLE ready = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    IAudioCaptureClient *capture = nullptr;
    if (FAILED(hr = client->SetEventHandle(ready)) || FAILED(hr = client->GetService(IID_AudioCaptureClient, reinterpret_cast<void **>(&capture)))
        || FAILED(hr = client->Start())) {
        return fail("init_failed", "The sound capture wouldn't start", hr);
    }
    report("{\"event\":\"started\"}");
    std::thread(watch_stdin).detach();

    LARGE_INTEGER frequency, started, now;
    QueryPerformanceFrequency(&frequency);
    QueryPerformanceCounter(&started);
    uint64_t written = 0; // frames
    std::vector<uint8_t> silence;
    bool ok = true;
    while (ok && !stopping) {
        DWORD waited = WaitForSingleObject(ready, 20);
        UINT32 packet = 0;
        while (ok && SUCCEEDED(capture->GetNextPacketSize(&packet)) && packet > 0) {
            BYTE *data = nullptr;
            UINT32 frames = 0;
            DWORD flags = 0;
            if (FAILED(capture->GetBuffer(&data, &frames, &flags, nullptr, nullptr))) {
                ok = false;
                break;
            }
            const size_t size = static_cast<size_t>(frames) * BYTES_PER_FRAME;
            if (flags & AUDCLNT_BUFFERFLAGS_SILENT) {
                silence.assign(size, 0);
                ok = write_out(silence.data(), size);
            } else {
                ok = write_out(data, size);
            }
            written += frames;
            capture->ReleaseBuffer(frames);
        }
        // Nothing playing: Windows may send nothing at all. Keep the sound's clock going.
        if (ok && waited == WAIT_TIMEOUT) {
            QueryPerformanceCounter(&now);
            const uint64_t due = static_cast<uint64_t>((now.QuadPart - started.QuadPart) * SAMPLE_RATE / frequency.QuadPart);
            const uint64_t quiet = SAMPLE_RATE * QUIET_MS / 1000, slack = SAMPLE_RATE * SLACK_MS / 1000;
            if (due > written + quiet) {
                const uint64_t frames = due - slack - written;
                silence.assign(static_cast<size_t>(frames) * BYTES_PER_FRAME, 0);
                ok = write_out(silence.data(), silence.size());
                written += frames;
            }
        }
    }
    client->Stop();
    release(capture);
    release(client);
    CloseHandle(ready);
    return 0;
}
