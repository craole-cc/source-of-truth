#!/bin/sh

# Helper: has_gum
#? Succeeds when `gum` is available.
has_gum() {
  command -v gum >/dev/null 2>&1
}

# Helper: term_width
#? Returns the current terminal width.
#? Falls back to 80 columns when it cannot be determined.
term_width() {
  if [ -n "${COLUMNS:-}" ]; then
    printf '%s\n' "${COLUMNS}"
  elif command -v tput >/dev/null 2>&1; then
    tput cols 2>/dev/null ||
      printf '80\n'
  else
    printf '80\n'
  fi
}

# Helper: print MODE [ARGUMENTS …]
#? Prints plain, styled, semantic, or tabular terminal output.
#? Styling gracefully degrades when `gum` is unavailable.
print() {
  _print_mode=${1:---}

  case ${_print_mode} in
  --bold | --heading)
    shift

    if has_gum; then
      gum style --bold -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --faint | --debug)
    shift

    if has_gum; then
      gum style --faint -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --italic)
    shift

    if has_gum; then
      gum style --italic -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --banner)
    shift

    if has_gum; then
      gum style \
        --bold \
        --foreground 212 \
        -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --success)
    shift

    if has_gum; then
      gum style \
        --foreground 2 \
        -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --error)
    shift

    if has_gum; then
      gum style \
        --foreground 1 \
        -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --warn | --warning)
    shift

    if has_gum; then
      gum style \
        --foreground 3 \
        -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --info)
    shift

    if has_gum; then
      gum style \
        --foreground 4 \
        -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  --table)
    shift
    print_table "$@"
    ;;
  --)
    shift

    if has_gum; then
      gum style -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  *)
    if has_gum; then
      gum style -- "$*"
    else
      printf '%s\n' "$*"
    fi
    ;;
  esac

  unset _print_mode
}

# Helper: print_table COLUMNS [--width WIDTH] [--separator SEP] [-- RECORD …]
#? Renders delimited records as a table.
#? Uses `gum table` when available and aligned text otherwise.
#? Records may be supplied after `--` or through `stdin`.
print_table() {
  _table_columns=""
  _table_min_width="${TABLE_FIRST_COL_WIDTH:-16}"
  _table_separator=","

  #> Parse table options
  while [ $# -gt 0 ]; do
    case $1 in
    --columns | -c)
      _table_columns=$2
      shift
      ;;
    --width | -w)
      _table_min_width=$2
      shift
      ;;
    --separator | -s)
      _table_separator=$2
      shift
      ;;
    --)
      shift
      break
      ;;
    -*)
      printf \
        'print --table /> Unknown option: %s\n' \
        "$1" >&2
      return 1
      ;;
    *)
      [ -z "${_table_columns}" ] &&
        _table_columns=$1
      ;;
    esac

    shift
  done

  if [ -z "${_table_columns}" ]; then
    printf \
      'print --table /> Missing required argument: --columns\n' \
      >&2
    return 1
  fi

  #> Normalize column names
  _table_header=$(
    printf '%s' "${_table_columns}" |
      awk -F, '{
				out = ""

				for (i = 1; i <= NF; i++) {
					gsub(/^[ \t]+|[ \t]+$/, "", $i)
					out = out (i > 1 ? "," : "") $i
				}

				print out
			}'
  )

  #> Avoid consuming an interactive shell when records are absent
  if [ $# -eq 0 ] && [ -t 0 ]; then
    printf \
      'print --table /> Missing table records\n' \
      >&2
    return 1
  fi

  if has_gum; then
    #> Configure `gum table`
    GUM_TABLE_BORDER_FOREGROUND="${GUM_TABLE_BORDER_FOREGROUND:-212}"
    GUM_TABLE_HEADER_FOREGROUND="${GUM_TABLE_HEADER_FOREGROUND:-212}"
    GUM_TABLE_CELL_FOREGROUND="${GUM_TABLE_CELL_FOREGROUND:-255}"
    GUM_TABLE_SELECTED_FOREGROUND="${GUM_TABLE_SELECTED_FOREGROUND:-255}"
    export GUM_TABLE_BORDER_FOREGROUND \
      GUM_TABLE_HEADER_FOREGROUND \
      GUM_TABLE_CELL_FOREGROUND \
      GUM_TABLE_SELECTED_FOREGROUND

    #> Render records through `gum`
    if [ $# -gt 0 ]; then
      for _table_record; do
        printf '%s\n' "${_table_record}"
      done
    else
      cat
    fi |
      awk \
        -v FS="${_table_separator}" \
        -v OFS="${_table_separator}" \
        -v w="${_table_min_width}" '
				{
					for (i = 1; i <= NF; i++)
						gsub(/^[ \t]+|[ \t]+$/, "", $i)

					printf "%-*s", w, $1

					for (i = 2; i <= NF; i++)
						printf "%s%s", OFS, $i

					printf "\n"
				}
			' |
      gum table \
        --print \
        --separator "${_table_separator}" \
        --columns "${_table_header}"
  else
    #> Render aligned plain-text fallback
    if [ $# -gt 0 ]; then
      for _table_record; do
        printf '%s\n' "${_table_record}"
      done
    else
      cat
    fi |
      awk \
        -v FS="${_table_separator}" \
        -v header="${_table_header}" \
        -v min="${_table_min_width}" '
				BEGIN {
					cols = split(header, headings, ",")

					for (i = 1; i <= cols; i++) {
						gsub(/^[ \t]+|[ \t]+$/, "", headings[i])
						width[i] = length(headings[i])
					}

					if (width[1] < min)
						width[1] = min
				}

				{
					row++

					for (i = 1; i <= NF; i++) {
						gsub(/^[ \t]+|[ \t]+$/, "", $i)

						cell[row, i] = $i

						if (length($i) > width[i])
							width[i] = length($i)
					}
				}

				END {
					for (i = 1; i <= cols; i++)
						printf "%-*s%s",
							width[i],
							headings[i],
							i < cols ? "  " : "\n"

					for (i = 1; i <= cols; i++) {
						for (j = 1; j <= width[i]; j++)
							printf "-"

						printf "%s",
							i < cols ? "  " : "\n"
					}

					for (r = 1; r <= row; r++)
						for (i = 1; i <= cols; i++)
							printf "%-*s%s",
								width[i],
								cell[r, i],
								i < cols ? "  " : "\n"
				}
			'
  fi

  printf '\n'

  unset _table_columns \
    _table_header \
    _table_min_width \
    _table_separator \
    _table_record
}
