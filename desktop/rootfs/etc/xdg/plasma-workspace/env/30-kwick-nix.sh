if [ -x /usr/bin/kwick-nix ] && [ -n "${HOME:-}" ]; then
	case ":${XDG_DATA_DIRS:=/usr/local/share:/usr/share}:" in
	*":$HOME/.nix-profile/share:"*) ;;
	*) XDG_DATA_DIRS=$XDG_DATA_DIRS:$HOME/.nix-profile/share:/nix/var/nix/profiles/default/share ;;
	esac
	case ":$PATH:" in
	*":$HOME/.nix-profile/bin:"*) ;;
	*) PATH=$HOME/.nix-profile/bin:$PATH:/nix/var/nix/profiles/default/bin ;;
	esac
	export XDG_DATA_DIRS PATH
	[ -f /etc/profile.d/40-kwick-nix.sh ] && . /etc/profile.d/40-kwick-nix.sh
fi
true
