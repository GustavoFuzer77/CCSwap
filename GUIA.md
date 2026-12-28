# Guia de uso do ccswap

[English](GUIDE.md)

Referência rápida para o dia a dia. O funcionamento interno e as limitações estão no [README](README.md), em inglês.

## Conceitos

- **Slot:** um nome (`pessoal`, `servico`) ligado a uma pasta de conta do Claude Code. O login fica nessa pasta, guardado pelo próprio Claude.
- **Troca automática:** é ligada por projeto e vale para as subpastas. Vem desligada.
- **Troca leve (`light`):** leva só um resumo e começa uma conversa nova.
- **Troca completa (`on`):** leva a conversa inteira.

## Instalar ou atualizar

Na pasta do ccswap:

```powershell
cargo install --path .
```

## Cadastrar contas

| Situação | Comando |
|---|---|
| A conta que você já usa com `claude` | `ccswap add pessoal --default` |
| Uma pasta de conta que já existe | `ccswap add servico --dir C:\Users\voce\.claude-servico` |
| Uma conta nova | `ccswap add outra` |
| Várias, uma a uma | `ccswap setup` |

**O login só é pedido se a pasta ainda não estiver logada.** Se já estiver, o `add` mostra `signed in as <e-mail>`. A mesma conta não pode ocupar dois slots.

## Abrir o Claude

```powershell
ccswap                              # na conta com mais folga
ccswap --account servico            # numa conta específica
ccswap --account servico --resume   # escolher uma conversa antiga dessa conta
ccswap --account servico --continue # voltar para a última conversa dela aqui
ccswap --model opus                 # argumentos do claude funcionam normalmente
```

`--account` só **abre** uma conta já cadastrada. Não cadastra nem pede login.

Se você abrir com `claude`, o ccswap não participa.

## Ligar a troca automática

Na pasta do projeto:

```powershell
ccswap auto light   # leva um resumo
ccswap auto on      # leva a conversa inteira
ccswap auto off     # desliga
```

| | `light` | `on` |
|---|---|---|
| Chega na outra conta | só o resumo | a conversa inteira |
| Gasto de limite na conta nova | menor | maior em conversas longas |
| Claude Code pede confirmação | não | sim |
| A conversa original | continua na conta antiga | continua na conta antiga |

Ao passar de 90%, o ccswap espera a resposta terminar e troca. Não digite nesse momento: o rascunho pode se perder.

## Trocar na mão

Saia do Claude e, na mesma pasta:

```powershell
ccswap switch --light           # com resumo, para a conta com mais folga
ccswap switch servico --light   # com resumo, para uma conta específica
ccswap switch                   # com a conversa inteira
```

Ele continua a conversa mais recente daquela pasta, entre todas as contas.

Na troca completa, o Claude Code avisa que a sessão é de outra conta. As opções já marcadas saem ou voltam; para continuar, escolha **Copy to … and continue** e depois **Continue**.

## Ver o uso

```powershell
ccswap list
```

```
pessoal          5h 7% · 7d 13%
servico          5h ? · 7d ?
```

- `?`: ainda não houve resposta nessa conta pelo ccswap. Conta como 0% na escolha.
- `reset`: a janela de limite já virou desde a última leitura.
- Os números são da última vez que a conta foi usada pelo ccswap, não ao vivo.

Dentro do Claude, o rodapé mostra a conta em uso: `⟳ servico · Opus · 5h 42% · 7d 18%`.

## Todos os comandos

| Comando | O que faz |
|---|---|
| `ccswap setup` | cadastra contas, uma a uma |
| `ccswap add <nome>` | cadastra uma conta |
| `ccswap login <nome>` | faz login num slot que está deslogado |
| `ccswap remove <nome>` | tira do rodízio, sem apagar a pasta |
| `ccswap list` | mostra contas e uso |
| `ccswap auto on\|light\|off` | troca automática neste projeto |
| `ccswap switch [nome] [--light]` | troca na mão |
| `ccswap sync <de> <para>` | copia `settings.json`, `CLAUDE.md` e `keybindings.json`, só os que faltam |
| `ccswap --help` | ajuda |

## Problemas comuns

**Entrou com a conta errada no slot.** Abra com `ccswap --account <nome>` e use `/login` dentro do Claude. No slot `--default`, isso também muda a conta do comando `claude`.

**Não trocou aos 90%.** Confira se:

- `ccswap list`, na pasta do projeto, mostra a troca automática ligada;
- o Claude foi aberto com `ccswap`;
- a outra conta está abaixo de 90%;
- não havia tarefas em segundo plano;
- não apareceu o aviso `can't repeat … on another account` ao abrir;
- você não abriu com `--settings`, que desliga a integração.

**Apareceram as boas-vindas ou "Trust this folder?".** É normal na primeira vez de cada conta ou de cada pasta naquela conta.

**A conta nova não tem meus plugins ou MCPs.** Eles são de cada conta e precisam ser instalados nela.

## Configuração

Fica em `~/.ccswap/config.json` (no Windows, `C:\Users\<você>\.ccswap\config.json`). Para trocar mais cedo, mude `threshold`:

```json
"threshold": 85
```
