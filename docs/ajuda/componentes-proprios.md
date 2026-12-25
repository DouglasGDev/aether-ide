# Seus próprios componentes

Monte um conjunto uma vez e use quantas vezes quiser, em qualquer projeto: uma busca de CEP, um cabeçalho, um formulário de endereço.

## Criar

- Ponha um **Container** na tela e, dentro dele, os componentes.
- Dê nomes e atribua os eventos como sempre.
- Selecione o Container e clique em **Guardar seleção…**, em **Meus componentes**, no alto da paleta. Também está em **Editar → Guardar como componente…**.
- Escolha um nome.

O que é guardado: o desenho, as propriedades, o estilo, os eventos e o texto das funções que eles chamam.

## Usar

Selecione onde quer (a tela ou um Container) e clique no nome em **Meus componentes**. Se já houver um componente com o mesmo nome, a cópia ganha um número, como `Cep2`, e ganha também a sua própria função, já apontando para os nomes novos.

A cópia é independente: mudar o componente guardado não muda as telas que já o usam.

## Mudar ou excluir

Para mudar, ajuste uma cópia e guarde de novo com o mesmo nome. Para excluir, clique com o botão direito no nome.

Os componentes ficam na pasta `Documentos/Aether/componentes`. Para levar a outro computador, copie os arquivos `.aethercomp`.

## O que ainda não dá

Ainda não é possível escrever um controle que se desenha sozinho, como um gráfico. Os componentes próprios são montados com os componentes que já existem.
