if [ -d /nix/var/nix/profiles/default ] && [ -n "${HOME:-}" ]; then
	NIX_PROFILES="/nix/var/nix/profiles/default $HOME/.nix-profile"
	export NIX_PROFILES
	if [ -z "${NIX_SSL_CERT_FILE:-}" ]; then
		if [ -e /etc/ssl/certs/ca-certificates.crt ]; then
			NIX_SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
		elif [ -e /nix/var/nix/profiles/default/etc/ssl/certs/ca-bundle.crt ]; then
			NIX_SSL_CERT_FILE=/nix/var/nix/profiles/default/etc/ssl/certs/ca-bundle.crt
		fi
		[ -n "${NIX_SSL_CERT_FILE:-}" ] && export NIX_SSL_CERT_FILE
	fi
	case ":$PATH:" in
	*":$HOME/.nix-profile/bin:"*) ;;
	*) PATH=$HOME/.nix-profile/bin:$PATH ;;
	esac
	case ":$PATH:" in
	*:/nix/var/nix/profiles/default/bin:*) ;;
	*) PATH=$PATH:/nix/var/nix/profiles/default/bin ;;
	esac
	export PATH
	__kn_dirs=${XDG_DATA_DIRS:-/usr/local/share:/usr/share}
	for __kn_d in "$HOME/.nix-profile/share" /nix/var/nix/profiles/default/share; do
		case ":$__kn_dirs:" in
		*":$__kn_d:"*) ;;
		*) __kn_dirs=$__kn_dirs:$__kn_d ;;
		esac
	done
	XDG_DATA_DIRS=$__kn_dirs
	export XDG_DATA_DIRS
	unset __kn_dirs __kn_d
fi
