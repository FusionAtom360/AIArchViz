// SPDX-License-Identifier: MIT
// The files behind a scene. Each one read is checked against manifest.sha256
// (T-642), and a load takes from the scene on screen what the manifest says is
// unchanged (T-669).

#pragma once

#include "CoreMinimal.h"
#include "Engine/Texture2D.h"
#include "Engine/TextureLightProfile.h"
#include "UObject/StrongObjectPtr.h"

namespace ArchViz
{
	class FModelSet;
	struct FMesh;

	/** The SHA-256 of `Bytes` in lowercase hex, as manifest.sha256 has it. */
	ARCHVIZBRIDGE_API FString Sha256Hex(const TArray<uint8>& Bytes);

	/**
	 * What one load read, and took from the load before it. What it shares with
	 * that load is never changed: the scene on screen draws it until the new
	 * one is whole, and stays as it is when the load fails.
	 */
	class ARCHVIZBRIDGE_API FAssetSet
	{
	public:
		/** For a load of `PackageDir`, which may take from `Before`. Reads the manifest. */
		FAssetSet(const FString& PackageDir, TSharedPtr<const FAssetSet> Before);
		FAssetSet(const FAssetSet&) = delete;
		FAssetSet& operator=(const FAssetSet&) = delete;

		/** Whether the folder had a manifest.sha256 when the load began. */
		bool HasManifest() const { return bManifest; }

		/**
		 * The file at package path `Path`, checked against its line in the
		 * manifest; false with `Error`. One that differs, has no line, or has
		 * a line and cannot be read is kept as `Damage`.
		 */
		bool ReadFile(const FString& Path, TArray<uint8>& Bytes, FString& Error);

		/**
		 * Why the package cannot be taken, naming the first file that is not as
		 * the manifest has it; empty while there is none. The load fails on it,
		 * also where it would do without the file.
		 */
		const FString& Damage() const { return Damaged; }

		/**
		 * Whether the file's line in manifest.sha256 is what it was at the load
		 * before. A file without a line is never unchanged.
		 */
		bool Unchanged(const FString& Path) const;

		/** A PNG file of the package as a texture, one per file and use; null with `Why`. */
		UTexture2D* Texture(const FString& Path, bool bSrgb, FString& Why);

		/** An IES file of the package as a light profile, one per file; null with `Why`. */
		UTextureLightProfile* Profile(const FString& Path, FString& Why);

		/** The triangles of an element's GLB file; null with `Error`. */
		TSharedPtr<const FMesh> Mesh(const FString& Path, FString& Error);

		/** Notes that `Path` was read from disk. */
		void CountRead(const FString& Path) { ReadFiles.Add(Path); }

		/** The package paths of the texture, profile and GLB files this load read. */
		const TArray<FString>& Read() const { return ReadFiles; }

		/** The folder loaded. */
		const FString& Folder() const { return Dir; }

		/** The models of the load before; null without one. */
		const FModelSet* ModelsBefore() const;

		/** Makes the next load read everything: the manifest moved under this one. */
		void Forget() { Hashes.Empty(); }

		/** The load is whole: lets go of the one before, and keeps its own models. */
		void Finish(TSharedPtr<const FModelSet> InModels);

	private:
		const FString Dir;
		TSharedPtr<const FAssetSet> Before;
		/** The SHA-256 of each file, by package path, as manifest.sha256 gives it. */
		TMap<FString, FString> Hashes;
		/** By path and use. */
		TMap<FString, TStrongObjectPtr<UTexture2D>> Textures;
		/** By path. */
		TMap<FString, TStrongObjectPtr<UTextureLightProfile>> Profiles;
		TMap<FString, TSharedPtr<const FMesh>> Meshes;
		TSharedPtr<const FModelSet> Models;
		TArray<FString> ReadFiles;
		FString Damaged;
		bool bManifest = false;
	};
}
