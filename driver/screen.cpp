// The virtual screen of NodeDesk: a driver that runs outside the core of Windows.
//
// Without a lit monitor Windows draws the desktop only a few times a second, or not at all. This driver gives it one
// screen that is always lit. It does nothing else:
//
// - The screen is there as long as its device. Only a program with the rights of Windows can make the device, and it
//   goes away with that program.
// - There is one command, and only a program with the rights of Windows or of an administrator can send it: the screen
//   can have one more size from now on.
// - The pictures that Windows draws for it are given back at once. Nothing looks at them or keeps them. NodeDesk sees
//   this screen the way it sees every other.
// - Whoever makes the device may say which size the screen should have. Everything else is fixed.

#include <windows.h>
#include <bugcodes.h>
#include <wudfwdm.h>
#include <wdf.h>
#include <iddcx.h>
#include <avrt.h>
#include <d3d11.h>
#include <dxgi1_5.h>
#include <wrl/client.h>
#include <initguid.h>
#include <devpropdef.h>
#include <new>

using Microsoft::WRL::ComPtr;

// {5B0F2D6E-3C57-4E0B-9B4A-6C1D8E7A2F90}, 2: width << 32 | height, as UINT64.
DEFINE_DEVPROPKEY(WANTED_SIZE, 0x5b0f2d6e, 0x3c57, 0x4e0b, 0x9b, 0x4a, 0x6c, 0x1d, 0x8e, 0x7a, 0x2f, 0x90, 2);

// How the guard finds the device: {8D0E5C1B-2A64-4F0D-9E37-51B7C4D2A6F3}
DEFINE_GUID(DOOR, 0x8d0e5c1b, 0x2a64, 0x4f0d, 0x9e, 0x37, 0x51, 0xb7, 0xc4, 0xd2, 0xa6, 0xf3);
// The one thing that it may say: this size too, as in WANTED_SIZE.
static const ULONG ALSO = CTL_CODE(FILE_DEVICE_UNKNOWN, 0x800, METHOD_BUFFERED, FILE_WRITE_ACCESS);

// The same every time, like everything by which Windows knows a monitor again.
// {C2A3B1F4-7D1E-4B7C-8C55-0E4F6A9D3B21}
static const GUID CONTAINER = {0xc2a3b1f4, 0x7d1e, 0x4b7c, {0x8c, 0x55, 0x0e, 0x4f, 0x6a, 0x9d, 0x3b, 0x21}};

struct Size {
    UINT32 width, height;
};
struct Mode {
    Size size;
    UINT32 rate;
};

static const Size SIZES[] = {
    {3840, 2160}, {3440, 1440}, {2880, 1800}, {2560, 1600}, {2560, 1440}, {2560, 1080}, {1920, 1200}, {1920, 1080},
    {1680, 1050}, {1600, 900},  {1440, 900},  {1366, 768},  {1280, 800},  {1280, 720},  {1024, 768},
};
static const UINT32 RATES[] = {60, 120};
static const Size USUAL = {1920, 1080};
// So many sizes of phones and other devices it knows at the same time.
static const UINT MOST_MORE = 8;
static const UINT MOST_MODES = (ARRAYSIZE(SIZES) + 1 + MOST_MORE) * ARRAYSIZE(RATES);

// How a monitor introduces itself. `describe` fills in the rest.
static BYTE s_edid[128] = {
    0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00,
    0x38, 0x8b, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x24, 0x01, 0x04, // NDK, model 1, number 1, 2026, version 1.4
    0xa5, 0x3c, 0x22, 0x78, 0x06,                                           // digital, 8 bits, 60 x 34 cm, sRGB
    0xee, 0x91, 0xa3, 0x54, 0x4c, 0x99, 0x26, 0x0f, 0x50, 0x54,             // the colours of sRGB
    0x00, 0x00, 0x00,
    0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
    0x02, 0x3a, 0x80, 0x18, 0x71, 0x38, 0x2d, 0x40, 0x58, 0x2c, 0x45, 0x00, 0x58, 0x54, 0x21, 0x00, 0x00, 0x1e, // 1920 x 1080
    0x00, 0x00, 0x00, 0xfc, 0x00, 'N', 'o', 'd', 'e', 'D', 'e', 's', 'k', '\n', ' ', ' ', ' ', ' ',
    0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00,
};

// There is only one such device, see the guard.
static Size s_wanted = USUAL;
// What devices asked for since then, the newest first.
static Size s_more[MOST_MORE];
static UINT s_count = 0;
static SRWLOCK s_lock = SRWLOCK_INIT;

static bool operator==(const Size& a, const Size& b) {
    return a.width == b.width && a.height == b.height;
}

static bool sensible(const Size& size) {
    return size.width >= 640 && size.width <= 7680 && size.height >= 480 && size.height <= 7680 &&
           size.width % 2 == 0 && size.height % 2 == 0;
}

// Each size is a monitor with a number of its own. So Windows remembers for each what a person set, such as the size of
// the text, and a new one begins with the wanted size and not with the one from last time.
static void describe() {
    s_edid[12] = static_cast<BYTE>(s_wanted.height);
    s_edid[13] = static_cast<BYTE>(s_wanted.height >> 8);
    s_edid[14] = static_cast<BYTE>(s_wanted.width);
    s_edid[15] = static_cast<BYTE>(s_wanted.width >> 8);
    BYTE sum = 0;
    for (UINT i = 0; i < 127; i++) sum += s_edid[i];
    s_edid[127] = static_cast<BYTE>(0 - sum);
}

// Every size that the screen can have, the wanted one first.
static UINT sizes(Size (&to)[MOST_MODES]) {
    UINT count = 0;
    auto add = [&](const Size& size) {
        for (UINT i = 0; i < count; i++) if (to[i] == size) return;
        to[count++] = size;
    };
    add(s_wanted);
    AcquireSRWLockShared(&s_lock);
    for (UINT i = 0; i < s_count; i++) add(s_more[i]);
    ReleaseSRWLockShared(&s_lock);
    for (const Size& size : SIZES) add(size);
    return count;
}

static UINT modes(Mode (&to)[MOST_MODES]) {
    Size all[MOST_MODES];
    UINT known = sizes(all), count = 0;
    for (UINT i = 0; i < known; i++) for (UINT32 rate : RATES) to[count++] = {all[i], rate};
    return count;
}

// False if the screen has this size already.
static bool learn(const Size& size) {
    Size all[MOST_MODES];
    UINT known = sizes(all);
    for (UINT i = 0; i < known; i++) if (all[i] == size) return false;
    AcquireSRWLockExclusive(&s_lock);
    if (s_count < MOST_MORE) s_count++;
    for (UINT i = s_count - 1; i > 0; i--) s_more[i] = s_more[i - 1];
    s_more[0] = size;
    ReleaseSRWLockExclusive(&s_lock);
    return true;
}

static DISPLAYCONFIG_VIDEO_SIGNAL_INFO signal(const Mode& mode, bool monitor) {
    DISPLAYCONFIG_VIDEO_SIGNAL_INFO info = {};
    info.totalSize.cx = info.activeSize.cx = mode.size.width;
    info.totalSize.cy = info.activeSize.cy = mode.size.height;
    info.AdditionalSignalInfo.vSyncFreqDivider = monitor ? 0 : 1;
    info.AdditionalSignalInfo.videoStandard = 255;
    info.vSyncFreq = {mode.rate, 1};
    info.hSyncFreq = {mode.rate * mode.size.height, 1};
    info.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE;
    info.pixelRate = static_cast<UINT64>(mode.rate) * mode.size.width * mode.size.height;
    return info;
}

// Takes the pictures from Windows and gives them back, on a thread of its own, until Windows wants no more.
class Taker {
public:
    static Taker* start(const IDARG_IN_SETSWAPCHAIN& in) {
        ComPtr<IDXGIFactory5> factory;
        ComPtr<IDXGIAdapter1> card;
        if (FAILED(CreateDXGIFactory2(0, IID_PPV_ARGS(&factory))) ||
            FAILED(factory->EnumAdapterByLuid(in.RenderAdapterLuid, IID_PPV_ARGS(&card)))) return nullptr;
        ComPtr<ID3D11Device> device;
        ComPtr<IDXGIDevice> dxgi;
        if (FAILED(D3D11CreateDevice(card.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                                     nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, nullptr)) ||
            FAILED(device.As(&dxgi))) return nullptr;
        Taker* taker = new (std::nothrow) Taker(in, dxgi);
        if (!taker) return nullptr;
        taker->m_end = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        taker->m_thread = taker->m_end ? CreateThread(nullptr, 0, run, taker, 0, nullptr) : nullptr;
        if (taker->m_thread) return taker;
        delete taker;
        return nullptr;
    }

    ~Taker() {
        if (m_thread) {
            SetEvent(m_end);
            WaitForSingleObject(m_thread, INFINITE);
            CloseHandle(m_thread);
        }
        if (m_end) CloseHandle(m_end);
    }

private:
    Taker(const IDARG_IN_SETSWAPCHAIN& in, ComPtr<IDXGIDevice> device)
        : m_chain(in.hSwapChain), m_next(in.hNextSurfaceAvailable), m_device(device) {}

    static DWORD WINAPI run(void* self) {
        DWORD task = 0;
        HANDLE hurry = AvSetMmThreadCharacteristicsW(L"Distribution", &task);
        auto taker = static_cast<Taker*>(self);
        taker->take();
        // Windows makes a new one if the screen is still wanted.
        WdfObjectDelete(taker->m_chain);
        if (hurry) AvRevertMmThreadCharacteristics(hurry);
        return 0;
    }

    void take() {
        IDARG_IN_SWAPCHAINSETDEVICE device = {m_device.Get()};
        if (FAILED(IddCxSwapChainSetDevice(m_chain, &device))) return;
        for (;;) {
            IDARG_OUT_RELEASEANDACQUIREBUFFER picture = {};
            HRESULT got = IddCxSwapChainReleaseAndAcquireBuffer(m_chain, &picture);
            if (got == E_PENDING) {
                HANDLE either[] = {m_end, m_next};
                DWORD which = WaitForMultipleObjects(ARRAYSIZE(either), either, FALSE, 16);
                if (which != WAIT_OBJECT_0 + 1 && which != WAIT_TIMEOUT) return;
            } else if (SUCCEEDED(got)) {
                if (picture.MetaData.pSurface) picture.MetaData.pSurface->Release();
                if (FAILED(IddCxSwapChainFinishedProcessingFrame(m_chain))) return;
                if (WaitForSingleObject(m_end, 0) == WAIT_OBJECT_0) return;
            } else {
                return;
            }
        }
    }

    IDDCX_SWAPCHAIN m_chain;
    HANDLE m_next;
    ComPtr<IDXGIDevice> m_device;
    HANDLE m_end = nullptr;
    HANDLE m_thread = nullptr;
};

struct Device {
    IDDCX_ADAPTER adapter;
    IDDCX_MONITOR monitor;
};
WDF_DECLARE_CONTEXT_TYPE(Device);

// There is only one, see `s_wanted`.
static Device* s_device = nullptr;

struct Monitor {
    Taker* taker;
};
WDF_DECLARE_CONTEXT_TYPE(Monitor);

static EVT_WDF_DRIVER_DEVICE_ADD add;
static EVT_WDF_DEVICE_D0_ENTRY begin;
static EVT_WDF_OBJECT_CONTEXT_CLEANUP forget;
static EVT_IDD_CX_DEVICE_IO_CONTROL hear;
static EVT_IDD_CX_ADAPTER_INIT_FINISHED ready;
static EVT_IDD_CX_ADAPTER_COMMIT_MODES commit;
static EVT_IDD_CX_PARSE_MONITOR_DESCRIPTION parse;
static EVT_IDD_CX_MONITOR_GET_DEFAULT_DESCRIPTION_MODES defaults;
static EVT_IDD_CX_MONITOR_QUERY_TARGET_MODES targets;
static EVT_IDD_CX_MONITOR_ASSIGN_SWAPCHAIN assign;
static EVT_IDD_CX_MONITOR_UNASSIGN_SWAPCHAIN unassign;

extern "C" BOOL WINAPI DllMain(HINSTANCE, UINT, LPVOID) {
    return TRUE;
}

extern "C" DRIVER_INITIALIZE DriverEntry;
extern "C" NTSTATUS DriverEntry(PDRIVER_OBJECT driver, PUNICODE_STRING registry) {
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, add);
    return WdfDriverCreate(driver, registry, WDF_NO_OBJECT_ATTRIBUTES, &config, WDF_NO_HANDLE);
}

static NTSTATUS add(WDFDRIVER, PWDFDEVICE_INIT init) {
    WDF_PNPPOWER_EVENT_CALLBACKS power;
    WDF_PNPPOWER_EVENT_CALLBACKS_INIT(&power);
    power.EvtDeviceD0Entry = begin;
    WdfDeviceInitSetPnpPowerEventCallbacks(init, &power);

    IDD_CX_CLIENT_CONFIG config;
    IDD_CX_CLIENT_CONFIG_INIT(&config);
    config.EvtIddCxDeviceIoControl = hear;
    config.EvtIddCxAdapterInitFinished = ready;
    config.EvtIddCxAdapterCommitModes = commit;
    config.EvtIddCxParseMonitorDescription = parse;
    config.EvtIddCxMonitorGetDefaultDescriptionModes = defaults;
    config.EvtIddCxMonitorQueryTargetModes = targets;
    config.EvtIddCxMonitorAssignSwapChain = assign;
    config.EvtIddCxMonitorUnassignSwapChain = unassign;
    NTSTATUS status = IddCxDeviceInitConfig(init, &config);
    if (!NT_SUCCESS(status)) return status;

    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, Device);
    WDFDEVICE device;
    status = WdfDeviceCreate(&init, &attributes, &device);
    if (!NT_SUCCESS(status)) return status;
    status = WdfDeviceCreateDeviceInterface(device, &DOOR, nullptr);
    if (!NT_SUCCESS(status)) return status;
    return IddCxDeviceInitialize(device);
}

// The size that whoever made the device asked for, if it makes sense.
static Size wanted(WDFDEVICE device) {
    WDF_DEVICE_PROPERTY_DATA which;
    WDF_DEVICE_PROPERTY_DATA_INIT(&which, &WANTED_SIZE);
    UINT64 value = 0;
    ULONG length = 0;
    DEVPROPTYPE type = DEVPROP_TYPE_EMPTY;
    NTSTATUS status = WdfDeviceQueryPropertyEx(device, &which, sizeof(value), &value, &length, &type);
    Size size = {static_cast<UINT32>(value >> 32), static_cast<UINT32>(value)};
    bool good = NT_SUCCESS(status) && type == DEVPROP_TYPE_UINT64 && length == sizeof(value) && sensible(size);
    return good ? size : USUAL;
}

static NTSTATUS begin(WDFDEVICE device, WDF_POWER_DEVICE_STATE) {
    Device* own = WdfObjectGet_Device(device);
    // After the PC slept it is still there.
    if (own->adapter) return STATUS_SUCCESS;
    s_wanted = wanted(device);
    describe();

    IDDCX_ENDPOINT_VERSION version = {};
    version.Size = sizeof(version);
    version.MajorVer = 1;
    IDDCX_ADAPTER_CAPS caps = {};
    caps.Size = sizeof(caps);
    caps.MaxMonitorsSupported = 1;
    caps.EndPointDiagnostics.Size = sizeof(caps.EndPointDiagnostics);
    caps.EndPointDiagnostics.GammaSupport = IDDCX_FEATURE_IMPLEMENTATION_NONE;
    caps.EndPointDiagnostics.TransmissionType = IDDCX_TRANSMISSION_TYPE_WIRED_OTHER;
    caps.EndPointDiagnostics.pEndPointFriendlyName = L"NodeDesk";
    caps.EndPointDiagnostics.pEndPointManufacturerName = L"NodeDesk";
    caps.EndPointDiagnostics.pEndPointModelName = L"Virtual screen";
    caps.EndPointDiagnostics.pFirmwareVersion = &version;
    caps.EndPointDiagnostics.pHardwareVersion = &version;

    // Windows can be ready before the call below is over.
    s_device = own;
    IDARG_IN_ADAPTER_INIT in = {};
    in.WdfDevice = device;
    in.pCaps = &caps;
    IDARG_OUT_ADAPTER_INIT out = {};
    NTSTATUS status = IddCxAdapterInitAsync(&in, &out);
    if (NT_SUCCESS(status)) own->adapter = out.AdapterObject;
    return status;
}

static NTSTATUS plug_in(Device* own) {
    IDDCX_MONITOR_INFO info = {};
    info.Size = sizeof(info);
    info.MonitorType = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI;
    info.ConnectorIndex = 0;
    info.MonitorContainerId = CONTAINER;
    info.MonitorDescription.Size = sizeof(info.MonitorDescription);
    info.MonitorDescription.Type = IDDCX_MONITOR_DESCRIPTION_TYPE_EDID;
    info.MonitorDescription.DataSize = sizeof(s_edid);
    info.MonitorDescription.pData = s_edid;

    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, Monitor);
    attributes.EvtCleanupCallback = forget;
    IDARG_IN_MONITORCREATE create = {&attributes, &info};
    IDARG_OUT_MONITORCREATE created = {};
    NTSTATUS status = IddCxMonitorCreate(own->adapter, &create, &created);
    if (!NT_SUCCESS(status)) return status;
    IDARG_OUT_MONITORARRIVAL arrived = {};
    status = IddCxMonitorArrival(created.MonitorObject, &arrived);
    if (NT_SUCCESS(status)) own->monitor = created.MonitorObject;
    else WdfObjectDelete(created.MonitorObject);
    return status;
}

// The one screen is plugged in as soon as Windows is ready for it.
static NTSTATUS ready(IDDCX_ADAPTER adapter, const IDARG_IN_ADAPTER_INIT_FINISHED* in) {
    if (!NT_SUCCESS(in->AdapterInitStatus)) return STATUS_SUCCESS;
    s_device->adapter = adapter;
    return plug_in(s_device);
}

// The guard wants one more size. Windows reads the sizes of a screen only when it is plugged in.
static NTSTATUS also(WDFDEVICE device, WDFREQUEST request) {
    void* value = nullptr;
    NTSTATUS status = WdfRequestRetrieveInputBuffer(request, sizeof(UINT64), &value, nullptr);
    if (!NT_SUCCESS(status)) return status;
    UINT64 both = *static_cast<UINT64*>(value);
    Size size = {static_cast<UINT32>(both >> 32), static_cast<UINT32>(both)};
    if (!sensible(size)) return STATUS_INVALID_PARAMETER;
    Device* own = WdfObjectGet_Device(device);
    if (!own->monitor) return STATUS_DEVICE_NOT_READY;
    if (!learn(size)) return STATUS_SUCCESS;
    status = IddCxMonitorDeparture(own->monitor);
    if (!NT_SUCCESS(status)) return status;
    own->monitor = nullptr;
    return plug_in(own);
}

static VOID hear(WDFDEVICE device, WDFREQUEST request, size_t, size_t, ULONG what) {
    WdfRequestComplete(request, what == ALSO ? also(device, request) : STATUS_INVALID_DEVICE_REQUEST);
}

static NTSTATUS commit(IDDCX_ADAPTER, const IDARG_IN_COMMITMODES*) {
    return STATUS_SUCCESS;
}

static NTSTATUS list(IDDCX_MONITOR_MODE_ORIGIN origin, UINT room, IDDCX_MONITOR_MODE* to, UINT* count, UINT* best) {
    Mode all[MOST_MODES];
    *count = modes(all);
    *best = 0;
    if (room == 0) return STATUS_SUCCESS;
    if (room < *count) return STATUS_BUFFER_TOO_SMALL;
    for (UINT i = 0; i < *count; i++) {
        to[i] = {};
        to[i].Size = sizeof(to[i]);
        to[i].Origin = origin;
        to[i].MonitorVideoSignalInfo = signal(all[i], true);
    }
    return STATUS_SUCCESS;
}

static NTSTATUS parse(const IDARG_IN_PARSEMONITORDESCRIPTION* in, IDARG_OUT_PARSEMONITORDESCRIPTION* out) {
    return list(IDDCX_MONITOR_MODE_ORIGIN_MONITORDESCRIPTOR, in->MonitorModeBufferInputCount, in->pMonitorModes,
                &out->MonitorModeBufferOutputCount, &out->PreferredMonitorModeIdx);
}

static NTSTATUS defaults(IDDCX_MONITOR, const IDARG_IN_GETDEFAULTDESCRIPTIONMODES* in, IDARG_OUT_GETDEFAULTDESCRIPTIONMODES* out) {
    return list(IDDCX_MONITOR_MODE_ORIGIN_DRIVER, in->DefaultMonitorModeBufferInputCount, in->pDefaultMonitorModes,
                &out->DefaultMonitorModeBufferOutputCount, &out->PreferredMonitorModeIdx);
}

static NTSTATUS targets(IDDCX_MONITOR, const IDARG_IN_QUERYTARGETMODES* in, IDARG_OUT_QUERYTARGETMODES* out) {
    Mode all[MOST_MODES];
    UINT count = modes(all);
    out->TargetModeBufferOutputCount = count;
    if (in->TargetModeBufferInputCount < count) return STATUS_SUCCESS;
    for (UINT i = 0; i < count; i++) {
        IDDCX_TARGET_MODE& mode = in->pTargetModes[i];
        mode = {};
        mode.Size = sizeof(mode);
        mode.TargetVideoSignalInfo.targetVideoSignalInfo = signal(all[i], false);
    }
    return STATUS_SUCCESS;
}

static NTSTATUS assign(IDDCX_MONITOR monitor, const IDARG_IN_SETSWAPCHAIN* in) {
    Monitor* own = WdfObjectGet_Monitor(monitor);
    delete own->taker;
    own->taker = Taker::start(*in);
    // Windows tries it again with a new one.
    if (!own->taker) WdfObjectDelete(in->hSwapChain);
    return STATUS_SUCCESS;
}

static NTSTATUS unassign(IDDCX_MONITOR monitor) {
    Monitor* own = WdfObjectGet_Monitor(monitor);
    delete own->taker;
    own->taker = nullptr;
    return STATUS_SUCCESS;
}

static void forget(WDFOBJECT monitor) {
    unassign(static_cast<IDDCX_MONITOR>(monitor));
}
