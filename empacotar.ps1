# Monta o .zip da versão para Windows em dist\. Não publica nada.
#
#   powershell -ExecutionPolicy Bypass -File .\empacotar.ps1

$ErrorActionPreference = 'Stop'
$raiz = $PSScriptRoot
$versao = (Select-String -Path "$raiz\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$nome = "aether-ide-$versao-windows-x64"
$dist = Join-Path $raiz 'dist'
$pasta = Join-Path $dist $nome
$alvo = Join-Path $raiz 'target\pacote'

# Os caminhos desta máquina saem do binário: viram "~", "aether" e "cargo".
$flags = @("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$raiz=aether", '-Cstrip=symbols')
if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=cargo" }
$antes = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --locked --release -p aether-ide --features pacote --target-dir $alvo
    if ($LASTEXITCODE -ne 0) { throw 'A compilação falhou.' }
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $antes
}

if (Test-Path $pasta) { Remove-Item -Recurse -Force $pasta }
New-Item -ItemType Directory -Force $pasta | Out-Null
Copy-Item "$alvo\release\aether-ide.exe" $pasta
Copy-Item "$raiz\distribuicao\LEIA-ME.txt" $pasta
& "$raiz\distribuicao\licencas.ps1" -Raiz $raiz -Saida "$pasta\LICENCAS-DE-TERCEIROS.txt"

# Só o que está no Git: nada de app gerado, cópia de teste ou rascunho local.
$arquivos = git -C $raiz ls-files -- crates/aether-core crates/aether-runtime crates/aether-data examples docs/ajuda LICENSE-MIT LICENSE-APACHE Cargo.lock
if ($LASTEXITCODE -ne 0 -or -not $arquivos) { throw 'Não consegui listar os arquivos pelo git.' }
foreach ($arquivo in $arquivos) {
    $destino = Join-Path $pasta $arquivo
    New-Item -ItemType Directory -Force (Split-Path $destino) | Out-Null
    Copy-Item (Join-Path $raiz $arquivo) $destino
}

# O runtime herda versão e dependências do workspace; no pacote só entram os três crates
# que o app gerado usa.
$manifesto = [IO.File]::ReadAllText("$raiz\Cargo.toml")
$membros = "members = [`n    `"crates/aether-core`",`n    `"crates/aether-runtime`",`n    `"crates/aether-data`",`n]"
$manifesto = [regex]::Replace($manifesto, '(?s)members\s*=\s*\[.*?\]', $membros)
[IO.File]::WriteAllText("$pasta\Cargo.toml", $manifesto, (New-Object Text.UTF8Encoding $false))

# Conferência: se o binário ainda citar um caminho daqui, o pacote não sai.
$bytes = [Text.Encoding]::GetEncoding(28591)
$binario = $bytes.GetString([IO.File]::ReadAllBytes("$pasta\aether-ide.exe"))
$daqui = @($env:USERPROFILE, $raiz, "\Users\$env:USERNAME") | ForEach-Object { $_; $_.Replace('\', '/') }
foreach ($caminho in $daqui) {
    $procurado = $bytes.GetString([Text.Encoding]::UTF8.GetBytes($caminho))
    if ($binario.IndexOf($procurado, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "O binário ainda cita um caminho desta máquina: $caminho"
    }
}

$zip = "$pasta.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $dist $nome
if ($LASTEXITCODE -ne 0) { throw 'Não consegui compactar.' }

"Pacote: $zip"
"Tamanho: {0:N1} MB" -f ((Get-Item $zip).Length / 1MB)
"SHA-256: $((Get-FileHash $zip -Algorithm SHA256).Hash)"
