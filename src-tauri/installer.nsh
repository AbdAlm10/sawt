; The speech engine needs Microsoft's Visual C++ runtime. Most machines have it; fetch it from Microsoft otherwise.
!macro NSIS_HOOK_POSTINSTALL
  SetRegView 64
  ReadRegDWORD $0 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ${If} $0 != 1
    DetailPrint "Microsoft Visual C++ Runtime"
    NSISdl::download "https://aka.ms/vs/17/release/vc_redist.x64.exe" "$TEMP\vc_redist.x64.exe"
    Pop $0
    ${If} $0 == "success"
      ExecWait '"$TEMP\vc_redist.x64.exe" /install /passive /norestart'
      Delete "$TEMP\vc_redist.x64.exe"
    ${EndIf}
  ${EndIf}
!macroend
