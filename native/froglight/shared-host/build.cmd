@echo off
setlocal
rem Run from an x64 MSVC developer prompt. Both paths are required.
if "%~2"=="" exit /b 64
set "sdk=%~f1"
set "out=%~f2"
if not exist "%out%" mkdir "%out%" || exit /b 1
node "%~dp0generate-mascot.cjs" --check || exit /b 2
node "%~dp0catalog.cjs" "%sdk%" "%out%\catalog.h" || exit /b 3
rem Windows 10+ supplies the UCRT. Keep the compiler runtime linked statically.
cl /nologo /std:c++17 /utf-8 /O1 /GL /Gy /Gw /W4 /MT /guard:cf /I"%out%" /Fo"%out%\launcher.obj" /Fe"%out%\froglight-launcher.exe" "%~dp0launcher.cpp" /link /NODEFAULTLIB:libucrt.lib ucrt.lib /LTCG /SUBSYSTEM:WINDOWS /OPT:REF,ICF /INCREMENTAL:NO /GUARD:CF user32.lib gdi32.lib gdiplus.lib comctl32.lib shell32.lib shlwapi.lib comdlg32.lib bcrypt.lib ole32.lib
exit /b %errorlevel%
