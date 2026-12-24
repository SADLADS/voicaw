/* fxc.exe's job for one shader, through d3dcompiler_47.dll, so it runs under Wine:
   compile.exe shaders.hlsl <entry point> <profile> <output> */
#define COBJMACROS
#include <windows.h>
#include <d3dcompiler.h>
#include <stdio.h>
int main(int c, char **a) {
    pD3DCompile compile = (pD3DCompile)GetProcAddress(LoadLibraryA("d3dcompiler_47.dll"), "D3DCompile");
    static char src[1 << 20];
    FILE *f = fopen(a[1], "rb");
    size_t n = fread(src, 1, sizeof src, f);
    fclose(f);
    ID3DBlob *out = NULL, *err = NULL;
    HRESULT hr = compile(src, n, a[1], NULL, NULL, a[2], a[3], D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &out, &err);
    if (FAILED(hr)) { printf("%s: %08lx %s\n", a[2], hr, err ? (char *)err->lpVtbl->GetBufferPointer(err) : ""); return 1; }
    f = fopen(a[4], "wb");
    fwrite(out->lpVtbl->GetBufferPointer(out), 1, out->lpVtbl->GetBufferSize(out), f);
    fclose(f);
    return 0;
}
