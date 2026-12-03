package main

import (
	"strings"
	"testing"
)

func avcodecRepo() *DB {
	return newTestDB(
		mkPkg("Package: libavcodec61", "Version: 7:7.1.5-0+deb13u1"),
		mkPkg("Package: libavcodec-extra61", "Version: 7:7.1.5-0+deb13u1",
			"Provides: libavcodec61 (= 7:7.1.5-0+deb13u1)", "Conflicts: libavcodec61"),
		mkPkg("Package: libavcodec-extra", "Version: 7:7.1.5-0+deb13u1", "Depends: libavcodec-extra61 (= 7:7.1.5-0+deb13u1)"),
		mkPkg("Package: ffmpeg", "Version: 7:7.1.5-0+deb13u1", "Depends: libavcodec61 (>= 7:7.1)"),
		mkPkg("Package: player", "Version: 1.0", "Depends: libavcodec61 (>= 7:7.0) | libavcodec-extra61 (>= 7:7.0)"),
	)
}

func TestProvidingReplacementWinsOverRealPackage(t *testing.T) {
	setupMA(t)
	got, err := resolveKeys(t, avcodecRepo(), "ffmpeg", "player", "libavcodec-extra")
	if err != nil {
		t.Fatalf("resolve: %v", err)
	}
	wantKeys(t, got, "ffmpeg", "player", "libavcodec-extra", "libavcodec-extra61")
}

func TestProvidingReplacementInAnyRequestOrder(t *testing.T) {
	setupMA(t)
	got, err := resolveKeys(t, avcodecRepo(), "libavcodec-extra", "ffmpeg")
	if err != nil {
		t.Fatalf("resolve: %v", err)
	}
	wantKeys(t, got, "ffmpeg", "libavcodec-extra", "libavcodec-extra61")
}

func TestExplicitRequestOfReplacedPackageStillConflicts(t *testing.T) {
	setupMA(t)
	_, err := resolveKeys(t, avcodecRepo(), "libavcodec61", "libavcodec-extra61")
	if err == nil || !strings.Contains(err.Error(), "cannot install both") {
		t.Fatalf("err = %v, want a conflict", err)
	}
}

func TestProvideTooOldForDependentStillConflicts(t *testing.T) {
	setupMA(t)
	db := newTestDB(
		mkPkg("Package: libfoo2", "Version: 2.5"),
		mkPkg("Package: libfoo2-alt", "Version: 1.0", "Provides: libfoo2 (= 2.0)", "Conflicts: libfoo2", "Replaces: libfoo2"),
		mkPkg("Package: app", "Version: 1.0", "Depends: libfoo2 (>= 2.5)"),
	)
	_, err := resolveKeys(t, db, "app", "libfoo2-alt")
	if err == nil {
		t.Fatalf("expected a conflict when the provided version cannot satisfy app")
	}
}

func TestConflictWithoutProvidesIsUnchanged(t *testing.T) {
	setupMA(t)
	db := newTestDB(
		mkPkg("Package: a", "Version: 1.0"),
		mkPkg("Package: b", "Version: 1.0", "Conflicts: a", "Replaces: a"),
		mkPkg("Package: c", "Version: 1.0", "Depends: a"),
	)
	_, err := resolveKeys(t, db, "c", "b")
	if err == nil || !strings.Contains(err.Error(), "cannot install both") {
		t.Fatalf("err = %v, want a conflict", err)
	}
}
