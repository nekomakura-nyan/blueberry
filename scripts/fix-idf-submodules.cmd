@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fix-idf-submodules.ps1" %*
