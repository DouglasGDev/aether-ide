@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"
rem =====================================================================
rem  Aether — lançador de teste
rem  Compila o código do repositório (nunca um binário velho) e regera os
rem  apps de examples\*.aether, então contempla tudo que é alterado no
rem  workspace sem precisar editar este arquivo.
rem
rem  rodar.bat            abre o IDE com o primeiro exemplo carregado
rem  rodar.bat projeto    abre o IDE com o projeto multi-tela (examples\*\*.aetherproj)
rem  rodar.bat app        abre o app gerado no runtime nativo (wgpu)
rem  rodar.bat app loja   abre por nome: examples\loja_app ou examples\loja\loja_app
rem  rodar.bat test       quatro gates + contrato do codegen + cada exemplo
rem                       gerado compila no runtime (tela única e multi-tela,
rem                       inclusive os apps com conector SQLite/REST)
rem                       + a sonda clica as ações de cada desenho e confere
rem                       a origem de cada fonte (conector torto fecha o portão)
rem  rodar.bat validar    sonda em cada examples\*.aether e examples\*\*.aetherproj
rem  rodar.bat tudo       gates → gera exemplos → IDE
rem =====================================================================
set MODO=%~1
if "%MODO%"=="" set MODO=ide

rem A instancia antiga impede o cargo build de regravar o binario novo.
tasklist /FI "IMAGENAME eq aether-ide.exe" | findstr /i /c:"aether-ide.exe" 1>NUL
if %ERRORLEVEL%==0 echo Aviso: o IDE ja esta aberto - feche a janela antiga para rodar o codigo novo.
if /i "%MODO%"=="test" goto gates_only
if /i "%MODO%"=="validar" goto valida_only
if /i "%MODO%"=="app" goto preparar_app
if /i "%MODO%"=="projeto" goto projeto
if /i "%MODO%"=="tudo" goto tudo
if /i "%MODO%"=="ide" goto ide
echo Modo desconhecido: "%MODO%" — use ide, projeto, app, validar, test ou tudo.
exit /b 2
:valida_only
echo Validando cada desenho de examples\ com a sonda...
call :valida_exemplos || goto falhou
goto fim
:ide
echo [1/3] Compilando o workspace...
cargo build --locked --workspace || goto falhou
echo [2/3] Regerando os projetos de exemplo...
call :gerar_exemplos || goto falhou
echo [3/3] Abrindo o IDE com %EXEMPLO%...
start "" cargo run --locked -q -p aether-ide -- %EXEMPLO%
goto fim
:projeto
echo [1/3] Compilando o workspace...
cargo build --locked --workspace || goto falhou
echo [2/3] Regerando os projetos de exemplo...
call :gerar_exemplos || goto falhou
if not defined PROJETO (
  echo Nenhum examples\*\*.aetherproj encontrado - salve um projeto pelo IDE antes.
  goto falhou
)
echo [3/3] Abrindo o IDE com %PROJETO%...
start "" cargo run --locked -q -p aether-ide -- %PROJETO%
goto fim
:tudo
call :gates_only || goto falhou
call :gerar_exemplos || goto falhou
start "" cargo run --locked -q -p aether-ide -- %EXEMPLO%
goto fim
:preparar_app
call :gerar_exemplos || goto falhou
:app
rem "rodar.bat app loja" escolhe pelo nome; sem argumento fica o exemplo clássico.
set APP=
if not "%2"=="" if exist "examples\%2_app\Cargo.toml" set APP=examples\%2_app
if not "%2"=="" if exist "examples\%2\%2_app\Cargo.toml" set APP=examples\%2\%2_app
if "%APP%"=="" for %%f in ("%EXEMPLO%") do set APP=%%~dpnf_app
if not exist "%APP%\Cargo.toml" (
  echo Projeto gerado %APP% não encontrado.
  goto falhou
)
echo Abrindo %APP% no runtime nativo...
pushd "%APP%"
cargo run
set CODIGO=%ERRORLEVEL%
popd
if not "%CODIGO%"=="0" goto falhou
goto fim
:gates_only
echo fmt...
cargo fmt --all -- --check || exit /b 1
echo check...
cargo check --locked --workspace || exit /b 1
echo test...
cargo test --locked --workspace || exit /b 1
echo contrato do codegen (o projeto gerado compila)...
cargo test --locked -q -p aether-codegen -- --ignored || exit /b 1
echo clippy...
cargo clippy --locked --workspace --all-targets -- -D warnings || exit /b 1
rem Regerar os exemplos exige regravar o binario do IDE; com a janela aberta trava.
tasklist /FI "IMAGENAME eq aether-ide.exe" | findstr /i /c:"aether-ide.exe" 1>NUL
if %ERRORLEVEL%==0 (
  echo Aviso: o IDE esta aberto - checo so os apps ja gerados, sem regerar.
) else (
  echo regerando os exemplos...
  call :gerar_exemplos || exit /b 1
)
echo cada app gerado compila no runtime...
call :apps_compilam || exit /b 1
echo a sonda clica as ações de cada desenho...
call :valida_exemplos || exit /b 1
echo Gates verdes.
exit /b 0

:apps_compilam
set CONTADOS=0
rem Cada app gerado, com ou sem pasta de projeto: dir /s devolve o caminho cheio.
for /f "delims=" %%d in ('dir /b /s /ad examples\*_app 2^>nul') do (
  if exist "%%d\Cargo.toml" (
    set /a CONTADOS+=1
    call :check_app "%%d" || exit /b 1
  )
)
if "%CONTADOS%"=="0" (
  echo Nenhum examples\*_app encontrado - rode rodar.bat ide ou projeto antes.
  exit /b 1
)
echo   %CONTADOS% apps gerados compilam no runtime.
exit /b 0

:check_app
echo   cargo check em %~1...
pushd "%~1"
cargo check --quiet
set CODIGO=%ERRORLEVEL%
popd
if not "%CODIGO%"=="0" (
  echo O app gerado nao compila - quebrou o contrato codegen/runtime.
  exit /b 1
)
echo   %~1 compila.
exit /b 0
:valida_exemplos
set VALIDADOS=0
rem A mesma porta do botão Executar > Validar o app: cada ação declarada é clicada
rem pela sonda e conferida contra o desenho. Bloqueio aqui fecha o portão do test.
for %%f in (examples\*.aether) do (
  set /a VALIDADOS+=1
  cargo run --locked -q -p aether-runtime --bin aether-valida -- "%%f" || exit /b 1
)
for /d %%d in (examples\*) do (
  for %%f in ("%%d\*.aetherproj") do (
    set /a VALIDADOS+=1
    cargo run --locked -q -p aether-runtime --bin aether-valida -- "%%f" || exit /b 1
  )
)
if "%VALIDADOS%"=="0" (
  echo Nenhum desenho em examples\ para validar - salve um pelo IDE antes.
  exit /b 1
)
echo   %VALIDADOS% desenhos passaram pela sonda.
exit /b 0
:gerar_exemplos
set EXEMPLO=
set PROJETO=
for %%f in (examples\*.aether) do (
  if not defined EXEMPLO set EXEMPLO=%%f
  cargo run --locked -q -p aether-ide -- --gerar "%%f" || exit /b 1
)
rem Cada manifesto gera o app inteiro: um módulo por tela e um handlers.rs só.
for /d %%d in (examples\*) do (
  for %%f in ("%%d\*.aetherproj") do (
    if not defined PROJETO set PROJETO=%%f
    cargo run --locked -q -p aether-ide -- --gerar "%%f" || exit /b 1
  )
)
if not defined EXEMPLO (
  echo Nenhum examples\*.aether encontrado — salve um pelo IDE antes.
  exit /b 1
)
exit /b 0
:falhou
echo.
echo Algo falhou — corrija antes de fazer merge (ver AGENTS.md).
exit /b 1
:fim
exit /b 0
