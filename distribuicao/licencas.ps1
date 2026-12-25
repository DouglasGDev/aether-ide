# Gera os avisos de licença do que vai compilado dentro do aether-ide.exe.
# Chamado pelo empacotar.ps1, depois da compilação (os fontes já estão no cache do Cargo).

param(
    [Parameter(Mandatory)][string]$Raiz,
    [Parameter(Mandatory)][string]$Saida
)

$ErrorActionPreference = 'Stop'

$linhas = cargo tree --manifest-path "$Raiz\Cargo.toml" --locked -p aether-ide --features pacote `
    --target x86_64-pc-windows-msvc -e 'normal,no-proc-macro' --prefix none --format '{p}|{l}|{r}'
if ($LASTEXITCODE -ne 0 -or -not $linhas) { throw 'O cargo tree não listou as dependências.' }

$pacotes = @{}
foreach ($linha in $linhas) {
    $partes = ($linha -replace '\s*\(\*\)\s*$', '').Split('|')
    # Os crates deste repositório aparecem com o caminho da pasta; não são de terceiros.
    if ($partes[0] -match '\([A-Za-z]:\\') { continue }
    if ($partes[0] -notmatch '^(\S+) v(\S+)') { continue }
    $pacotes["$($Matches[1]) $($Matches[2])"] = [pscustomobject]@{
        Nome = $Matches[1]; Versao = $Matches[2]; Licenca = $partes[1]; Endereco = $partes[2]
    }
}

$registro = if ($env:CARGO_HOME) { "$env:CARGO_HOME\registry\src" } else { "$env:USERPROFILE\.cargo\registry\src" }
$textos = [ordered]@{}   # texto -> quem o usa
$semArquivo = @()

function Add-Texto([string]$texto, [string]$quem) {
    $chave = ($texto -replace "`r`n", "`n").Trim()
    if (-not $chave) { return }
    if (-not $textos.Contains($chave)) { $textos[$chave] = New-Object System.Collections.Generic.List[string] }
    if (-not $textos[$chave].Contains($quem)) { $textos[$chave].Add($quem) }
}

$ordenados = $pacotes.Keys | Sort-Object
foreach ($quem in $ordenados) {
    $p = $pacotes[$quem]
    $pasta = Get-ChildItem $registro -Directory |
        ForEach-Object { Join-Path $_.FullName "$($p.Nome)-$($p.Versao)" } |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $pasta) { throw "Não achei os fontes de $quem no cache do Cargo." }

    $arquivos = @(Get-ChildItem $pasta -File |
        Where-Object { $_.Name -match '^(licen[cs]e|copying|notice|unlicense|copyright)' })
    # NOTICE e COPYRIGHT acompanham a licença, não a substituem.
    if (-not ($arquivos | Where-Object { $_.Name -match '^(licen[cs]e|copying|unlicense)' })) {
        $semArquivo += $quem
    }
    # As fontes embutidas na interface trazem a licença junto delas.
    $fontes = Join-Path $pasta 'fonts'
    if (Test-Path $fontes) { $arquivos += @(Get-ChildItem $fontes -File -Filter '*.txt') }
    foreach ($arquivo in $arquivos) { Add-Texto ([IO.File]::ReadAllText($arquivo.FullName)) $quem }
}

# Quem publica o crate sem o arquivo da licença recebe o texto padrão dela.
$apache = [IO.File]::ReadAllText("$Raiz\LICENSE-APACHE")
$mit = [IO.File]::ReadAllText("$Raiz\LICENSE-MIT")
$permissaoMit = $mit.Substring($mit.IndexOf('Permission is hereby granted'))
foreach ($quem in $semArquivo) {
    $p = $pacotes[$quem]
    if ($p.Licenca -match 'Apache-2\.0') { Add-Texto $apache $quem }
    elseif ($p.Licenca -match '\bMIT\b') {
        Add-Texto "MIT License`n`nCopyright (c) the $($p.Nome) authors`n`n$permissaoMit" $quem
    }
    elseif ($p.Licenca -eq 'CC0-1.0') {
        Add-Texto 'CC0 1.0 Universal: https://creativecommons.org/publicdomain/zero/1.0/legalcode' $quem
    }
    else {
        # Mesma licença de outro crate que trouxe o arquivo.
        $irmao = $textos.Keys | Where-Object {
            $textos[$_] | Where-Object { $pacotes[$_].Licenca -eq $p.Licenca }
        } | Select-Object -First 1
        if (-not $irmao) { throw "Sem texto de licença para $quem ($($p.Licenca))." }
        Add-Texto $irmao $quem
    }
}

$doc = New-Object System.Text.StringBuilder
[void]$doc.AppendLine(@'
AVISOS DE TERCEIROS / THIRD-PARTY NOTICES

O Aether é distribuído sob MIT ou Apache 2.0 (LICENSE-MIT e LICENSE-APACHE). O programa
aether-ide.exe inclui as bibliotecas e fontes abaixo, cada uma sob a própria licença.
Onde há escolha ("OR"), vale a licença permissiva: MIT, Apache 2.0 ou equivalente.

Também vão no programa:
- a biblioteca padrão do Rust, MIT OR Apache-2.0, https://github.com/rust-lang/rust
- o SQLite, de domínio público, https://www.sqlite.org/copyright.html

BIBLIOTECAS
'@)
foreach ($quem in $ordenados) {
    $p = $pacotes[$quem]
    [void]$doc.AppendLine("- $quem | $($p.Licenca) | $($p.Endereco)")
}
[void]$doc.AppendLine("`r`nTEXTOS DAS LICENÇAS")
foreach ($texto in $textos.Keys) {
    [void]$doc.AppendLine("`r`n$('=' * 78)")
    [void]$doc.AppendLine("Vale para: $($textos[$texto] -join ', ')")
    [void]$doc.AppendLine("$('=' * 78)`r`n")
    [void]$doc.AppendLine(($texto -replace "`n", "`r`n"))
}

[IO.File]::WriteAllText($Saida, $doc.ToString(), (New-Object Text.UTF8Encoding $true))
"Avisos de terceiros: $($pacotes.Count) bibliotecas, $($textos.Count) textos, $($semArquivo.Count) com texto padrão."
