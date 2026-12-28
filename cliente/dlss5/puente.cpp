// Puente entre la app, que dibuja con OpenGL, y DLSS 5, que solo habla con Direct3D 12.
// Las dos comparten las mismas imágenes dentro de la tarjeta: aquí no pasa ninguna por el procesador.
// No va en el instalador ni en la app: se compila aparte y hace falta el archivo de NVIDIA. Ver LEEME.md.
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <wrl/client.h>
#include <cstdio>
#include <cstring>
#include <string>
#include "nvsdk_ngx.h"
#include "nvsdk_ngx_params.h"

using Microsoft::WRL::ComPtr;

namespace {
constexpr auto NEURAL = static_cast<NVSDK_NGX_Feature>(18);
constexpr int FRAMES = 3;
constexpr DXGI_FORMAT FORMATS[4] = {DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R16G16_FLOAT,
                                    DXGI_FORMAT_R16G16B16A16_FLOAT};
constexpr const char* NAMES[4] = {"DLSSNR.Color", "DLSSNR.Depth", "DLSSNR.MVec", "DLSSNR.Output"};

struct {
    ComPtr<ID3D12Device> device;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12CommandAllocator> memory[FRAMES];
    ComPtr<ID3D12GraphicsCommandList> list;
    // El de las órdenes de aquí, y el que comparte con OpenGL.
    ComPtr<ID3D12Fence> own, shared;
    UINT64 count = 0, used[FRAMES] = {};
    ComPtr<ID3D12Resource> images[4];
    HANDLE handles[4] = {}, fence = nullptr;
    NVSDK_NGX_Parameter* values = nullptr;
    NVSDK_NGX_Handle* feature = nullptr;
    bool started = false;
} g;

void wait(UINT64 value) {
    if (g.own && g.own->GetCompletedValue() < value) {
        g.own->SetEventOnCompletion(value, nullptr);
    }
}

bool begin() {
    const int slot = g.count % FRAMES;
    wait(g.used[slot]);
    return SUCCEEDED(g.memory[slot]->Reset()) && SUCCEEDED(g.list->Reset(g.memory[slot].Get(), nullptr));
}

bool end() {
    if (FAILED(g.list->Close())) return false;
    ID3D12CommandList* lists[] = {g.list.Get()};
    g.queue->ExecuteCommandLists(1, lists);
    g.used[g.count % FRAMES] = ++g.count;
    return SUCCEEDED(g.queue->Signal(g.own.Get(), g.count));
}

void turn(bool ready) {
    D3D12_RESOURCE_BARRIER all[4] = {};
    for (int i = 0; i < 4; i++) {
        const auto used = i == 3 ? D3D12_RESOURCE_STATE_UNORDERED_ACCESS : D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        const auto free = D3D12_RESOURCE_STATE_COMMON;
        all[i].Transition = {g.images[i].Get(), D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, ready ? free : used, ready ? used : free};
    }
    g.list->ResourceBarrier(4, all);
}

void drop() {
    wait(g.count);
    if (g.feature) NVSDK_NGX_D3D12_ReleaseFeature(g.feature);
    g.feature = nullptr;
    for (int i = 0; i < 4; i++) {
        if (g.handles[i]) CloseHandle(g.handles[i]);
        g.handles[i] = nullptr;
        g.images[i].Reset();
    }
}
}  // namespace

struct Shared {
    HANDLE images[4];
    UINT64 sizes[4];
    HANDLE fence;
};

#define API extern "C" __declspec(dllexport)

// Tarda un par de segundos. `luid` es la tarjeta con la que dibuja OpenGL. 0 es que todo va bien.
API int pdp_start(const unsigned char* luid, const wchar_t* folder) {
    if (g.started) return 0;
    LUID id;
    memcpy(&id, luid, sizeof id);
    ComPtr<IDXGIFactory4> factory;
    ComPtr<IDXGIAdapter1> card;
    if (FAILED(CreateDXGIFactory2(0, IID_PPV_ARGS(&factory))) || FAILED(factory->EnumAdapterByLuid(id, IID_PPV_ARGS(&card)))) return 1;
    if (FAILED(D3D12CreateDevice(card.Get(), D3D_FEATURE_LEVEL_12_0, IID_PPV_ARGS(&g.device)))) return 2;
    D3D12_COMMAND_QUEUE_DESC queue{};
    queue.Priority = D3D12_COMMAND_QUEUE_PRIORITY_HIGH;
    if (FAILED(g.device->CreateCommandQueue(&queue, IID_PPV_ARGS(&g.queue)))) return 3;
    for (auto& memory : g.memory) {
        if (FAILED(g.device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&memory)))) return 3;
    }
    if (FAILED(g.device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, g.memory[0].Get(), nullptr, IID_PPV_ARGS(&g.list)))) return 3;
    g.list->Close();
    if (FAILED(g.device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&g.own)))) return 4;
    if (FAILED(g.device->CreateFence(0, D3D12_FENCE_FLAG_SHARED, IID_PPV_ARGS(&g.shared)))) return 4;
    if (FAILED(g.device->CreateSharedHandle(g.shared.Get(), nullptr, GENERIC_ALL, nullptr, &g.fence))) return 4;
    NVSDK_NGX_FeatureCommonInfo info{};
    info.PathListInfo.Path = &folder;
    info.PathListInfo.Length = 1;
    // Para que NVIDIA no escriba registros por su cuenta exige que alguien los reciba.
    info.LoggingInfo.LoggingCallback = [](const char*, NVSDK_NGX_Logging_Level, NVSDK_NGX_Feature) {};
    info.LoggingInfo.MinimumLoggingLevel = NVSDK_NGX_LOGGING_LEVEL_ON;
    info.LoggingInfo.DisableOtherLoggingSinks = true;
    if (NVSDK_NGX_FAILED(NVSDK_NGX_D3D12_Init_with_ProjectID("6f0b1b0e-6a0e-4c55-9a53-2f1d0c7b5a11", NVSDK_NGX_ENGINE_TYPE_CUSTOM,
                                                             "1.0", folder, g.device.Get(), &info))) return 5;
    if (NVSDK_NGX_FAILED(NVSDK_NGX_D3D12_GetCapabilityParameters(&g.values)) || !g.values) return 6;
    g.started = true;
    return 0;
}

// Prepara las cuatro imágenes de ese tamaño: color, profundidad, movimiento y resultado.
API int pdp_open(int width, int height, float force, unsigned style, Shared* out) {
    if (!g.started || width < 64 || height < 64) return 10;
    drop();
    D3D12_HEAP_PROPERTIES heap{D3D12_HEAP_TYPE_DEFAULT};
    for (int i = 0; i < 4; i++) {
        D3D12_RESOURCE_DESC image{};
        image.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
        image.Width = width;
        image.Height = height;
        image.DepthOrArraySize = image.MipLevels = 1;
        image.Format = FORMATS[i];
        image.SampleDesc.Count = 1;
        image.Flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        if (FAILED(g.device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_SHARED, &image, D3D12_RESOURCE_STATE_COMMON, nullptr,
                                                     IID_PPV_ARGS(&g.images[i])))) return 11;
        if (FAILED(g.device->CreateSharedHandle(g.images[i].Get(), nullptr, GENERIC_ALL, nullptr, &g.handles[i]))) return 12;
        out->images[i] = g.handles[i];
        out->sizes[i] = g.device->GetResourceAllocationInfo(0, 1, &image).SizeInBytes;
    }
    out->fence = g.fence;
    auto* v = g.values;
    const unsigned w = width, h = height;
    for (auto [name, value] : {std::pair{"Width", w}, {"Height", h}, {"OutWidth", w}, {"OutHeight", h}, {"CreationNodeMask", 1u},
                               {"VisibilityNodeMask", 1u}, {"DLSSNR.Enabled", 1u}, {"DLSSNR.Width", w}, {"DLSSNR.Height", h},
                               {"DLSSNR.Hint.Render.Preset", 0u}, {"DLSSNR.Style", style}, {"DLSSNR.UseAutoMask", 0u},
                               {"DLSSNR.UICorrection", 0u}, {"DLSSNR.DepthInverted", 0u}}) v->Set(name, value);
    v->Set("PerfQualityValue", 2);
    v->Set("DLSSNR.Intensity", force);
    for (const char* name : {"DLSSNR.LocalStructureStrength", "DLSSNR.LocalToneStrength", "DLSSNR.MVecScaleX", "DLSSNR.MVecScaleY"}) v->Set(name, 1.0f);
    for (int i = 0; i < 4; i++) {
        const std::string part = std::string(NAMES[i]) + "Subrect";
        v->Set((part + "BaseX").c_str(), 0u);
        v->Set((part + "BaseY").c_str(), 0u);
        v->Set((part + "Width").c_str(), w);
        v->Set((part + "Height").c_str(), h);
        v->Set(NAMES[i], g.images[i].Get());
    }
    if (!begin()) return 13;
    const auto made = NVSDK_NGX_D3D12_CreateFeature(g.list.Get(), NEURAL, v, &g.feature);
    if (!end() || NVSDK_NGX_FAILED(made)) return 14;
    wait(g.count);
    return FAILED(g.device->GetDeviceRemovedReason()) ? 15 : 0;
}

// Espera a que OpenGL llegue a `from`, hace su parte y avisa con `to`. No detiene al procesador.
API int pdp_run(UINT64 from, UINT64 to, int fresh) {
    if (!g.feature || !begin()) return 20;
    g.queue->Wait(g.shared.Get(), from);
    g.values->Set("DLSSNR.Reset", static_cast<unsigned>(fresh != 0));
    turn(true);
    const auto done = NVSDK_NGX_D3D12_EvaluateFeature(g.list.Get(), g.feature, g.values, nullptr);
    turn(false);
    const bool sent = end();
    // Se avisa siempre: si no, OpenGL se quedaría esperando.
    g.queue->Signal(g.shared.Get(), to);
    return sent && !NVSDK_NGX_FAILED(done) ? 0 : 21;
}

API void pdp_close() { drop(); }
