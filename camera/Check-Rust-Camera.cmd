@echo off
setlocal
cd /d "%~dp0" || exit /b 1
if exist "out\BuddyCameraHost.exe" cd /d "out"
echo Checking the Rust camera without installing it...
BuddyCameraHost.exe --self-test-quality || goto failed
BuddyCameraHost.exe --self-test-demand || goto failed
echo Both camera checks passed.
pause
exit /b 0
:failed
echo Camera check failed. See the message above.
pause
exit /b 1
