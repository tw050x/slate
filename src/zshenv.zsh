# Written by slate, which points ZDOTDIR here so that zsh loads this file first. It hands
# straight over to your own config, then turns the prompt into slate's input field.

if [[ -n ${SLATE_ZDOTDIR+set} ]]; then
  export ZDOTDIR=$SLATE_ZDOTDIR
  unset SLATE_ZDOTDIR
else
  unset ZDOTDIR
fi
[[ -r ${ZDOTDIR:-$HOME}/.zshenv ]] && source ${ZDOTDIR:-$HOME}/.zshenv

_slate_run=$SLATE_RUN
unset SLATE_RUN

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
      [[ -n $_slate_run ]] && add-zle-hook-widget line-init _slate_line_init
      # Keep the slate command around when .zshrc sets the path from nothing.
      [[ -n $SLATE_BIN ]] && (( ! ${path[(Ie)$SLATE_BIN]} )) && path+=($SLATE_BIN)
      # What slate sends for shift+enter.
      zle -N _slate_newline
      local keymap
      for keymap in emacs viins vicmd; do
        bindkey -M $keymap '^[^M' _slate_newline
      done
    fi
  }

  _slate_newline() { LBUFFER+=$'\n' }

  # Run what this was opened for, as if it was typed.
  _slate_line_init() {
    add-zle-hook-widget -d line-init _slate_line_init
    BUFFER=$_slate_run
    unset _slate_run
    zle accept-line
  }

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

  # Leave another gap between the command and its output.
  _slate_preexec() {
    _slate_open=0
    print -rn -- $'\e]8;;slate:end\a \e]8;;\a\n\e]7501;state=clear:id=slate-starting\a'
  }

  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _slate_precmd
  add-zsh-hook preexec _slate_preexec
fi
