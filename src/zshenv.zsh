# Written by slate, which points ZDOTDIR here so that zsh loads this file first. It hands
# straight over to your own config, then turns the prompt into slate's input field.

if [[ -n ${SLATE_ZDOTDIR+set} ]]; then
  export ZDOTDIR=$SLATE_ZDOTDIR
  unset SLATE_ZDOTDIR
else
  unset ZDOTDIR
fi
[[ -r ${ZDOTDIR:-$HOME}/.zshenv ]] && source ${ZDOTDIR:-$HOME}/.zshenv

if [[ -o interactive ]]; then
  # Invisible links tell slate what each line is.
  _slate_end=$'%{\e]8;;\a%}'
  _slate_input=$'%{\e]8;;slate:input\a%}'
  _slate_gap=$'%{\e]8;;slate:gap\a%} '$_slate_end$'\n'
  _slate_sent=$'%{\e]8;;slate:sent\a%}'
  _slate_line=$'%{\e]8;;slate:line\a%}'

  _slate_open=0

  _slate_precmd() {
    # Empty and invalid commands never run, so they still need closing.
    (( _slate_open )) && _slate_preexec
    PROMPT="${_slate_input}→${_slate_end} "
    PROMPT2="${_slate_input} ${_slate_end} "
    RPROMPT=
    # Done here rather than at startup so that it comes after everything in .zshrc.
    if (( ! ${+_slate_ready} )); then
      typeset -g _slate_ready=1
      autoload -Uz add-zle-hook-widget
      add-zle-hook-widget line-finish _slate_line_finish
      # What slate sends for shift+enter.
      zle -N _slate_newline
      local keymap
      for keymap in emacs viins vicmd; do
        bindkey -M $keymap '^[^M' _slate_newline
      done
    fi
  }

  _slate_newline() { LBUFFER+=$'\n' }

  # On enter, leave a gap and put the time and folder on a line above the arrow. A long folder
  # loses its start, so that it all fits on one line.
  _slate_line_finish() {
    local -i room=$(( COLUMNS > 20 ? COLUMNS - 10 : 10 ))
    case $CONTEXT in
      start) PROMPT="${_slate_gap}${_slate_sent}%F{green}%*%f  %F{8}%${room}<…<%~%<<%f${_slate_end}"$'\n'"${_slate_line}→${_slate_end} " ;;
      cont) PROMPT2="${_slate_line} ${_slate_end} " ;;
      *) return ;;
    esac
    _slate_open=1
    zle reset-prompt
  }

  # Leave another gap between the command and its output, and name the tab after the command.
  _slate_preexec() {
    _slate_open=0
    local sent=${1:-${3-}}
    [[ -n $sent ]] && print -rn -- $'\e]2;slate:command '${sent//[[:cntrl:]]/ }$'\a'
    print -rn -- $'\e]8;;slate:end\a \e]8;;\a\n'
  }

  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _slate_precmd
  add-zsh-hook preexec _slate_preexec
fi
