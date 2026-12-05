@echo off
rem Builds dist\RepoRoost-Android-<version>.apk. See android\build.ps1 for what it needs.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "android\build.ps1"
set "RC=%ERRORLEVEL%"
if not defined CI pause
exit /b %RC%
