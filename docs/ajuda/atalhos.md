# Atalhos e erros comuns

## Atalhos

- **F1**: esta ajuda
- **F5**: compilar e rodar
- **Ctrl+F5**: parar o app
- **F6**: validar o app
- **F12**: ir do desenho ao código e voltar
- **Ctrl+S**: salvar tudo
- **Ctrl+G**: gerar o projeto Rust sem rodar
- **Ctrl+Z** e **Ctrl+Shift+Z**: desfazer e refazer
- **Ctrl+C**, **Ctrl+V**, **Ctrl+D**: copiar, colar, duplicar
- **Ctrl+A**: selecionar tudo
- **Delete**: remover o que está selecionado
- **Setas**: mover. **Shift+setas**: mudar o tamanho. **Ctrl+setas**: de 1 em 1 ponto
- **Ctrl+Shift+F** e **Ctrl+Shift+B**: trazer para a frente e mandar para trás
- **Ctrl+Tab** e **Ctrl+Shift+Tab**, no app: próxima aba e aba anterior

## Erros comuns do compilador

- `expected &str, found String`: ponha `&` antes da variável.
- `cannot find value`: a variável não foi criada com `let`, ou o nome está escrito diferente.
- `cannot assign twice to immutable variable`: declare com `let mut`.
- `use of unresolved module or unlinked crate`: a biblioteca não foi adicionada em **Projeto → Bibliotecas…**.
- `expected ;`: faltou o ponto e vírgula na linha de cima.
- `mismatched types` com números: não se mistura inteiro com decimal. Use `f64::from(n)` ou `n as f64`.

## O app abre mas não faz o esperado

- Confira o nome entre aspas: nome errado não dá erro, só não acha nada.
- Aperte **F6**: a validação clica nas ações do desenho e aponta o que não leva a lugar nenhum.
