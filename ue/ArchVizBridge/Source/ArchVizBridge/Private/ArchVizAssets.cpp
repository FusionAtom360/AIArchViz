// SPDX-License-Identifier: MIT

#include "ArchVizAssets.h"

#include "ArchVizIes.h"
#include "ArchVizRuntime.h"
#include "ArchVizScenePackage.h"
#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace ArchViz
{
	FAssetSet::FAssetSet(const FString& PackageDir, TSharedPtr<const FAssetSet> InBefore)
		: Dir(PackageDir), Before(MoveTemp(InBefore))
	{
		TArray<FString> Lines;
		bManifest = FFileHelper::LoadFileToStringArray(Lines, *(Dir / TEXT("manifest.sha256")));
		for (const FString& Line : Lines)
		{
			FString Hash, Path;
			if (Line.Split(TEXT("  "), &Hash, &Path))
			{
				Hashes.Add(Path, Hash);
			}
		}
	}

	bool FAssetSet::ReadFile(const FString& Path, TArray<uint8>& Bytes, FString& Error)
	{
		const FString* Listed = Hashes.Find(Path);
		if (!FFileHelper::LoadFileToArray(Bytes, *(Dir / Path)))
		{
			Error = FString::Printf(TEXT("cannot read %s"), *Path);
		}
		else if (!Listed)
		{
			Error = FString::Printf(TEXT("%s is not in manifest.sha256"), *Path);
		}
		else if (Sha256Hex(Bytes) != *Listed)
		{
			Error = FString::Printf(TEXT("%s differs from manifest.sha256"), *Path);
		}
		else
		{
			return true;
		}
		// A file neither there nor listed has nothing to be compared with: the
		// load says what it makes of it.
		if (Damaged.IsEmpty() && (Listed || IFileManager::Get().FileExists(*(Dir / Path))))
		{
			Damaged = Error;
		}
		return false;
	}

	bool FAssetSet::Unchanged(const FString& Path) const
	{
		const FString* Now = Hashes.Find(Path);
		const FString* Then = Before ? Before->Hashes.Find(Path) : nullptr;
		return Now && Then && *Now == *Then;
	}

	UTexture2D* FAssetSet::Texture(const FString& Path, bool bSrgb, FString& Why)
	{
		const FString Key = FString::Printf(TEXT("%s|%d"), *Path, bSrgb ? 1 : 0);
		if (const TStrongObjectPtr<UTexture2D>* Found = Textures.Find(Key))
		{
			return Found->Get();
		}
		if (const TStrongObjectPtr<UTexture2D>* Kept = Unchanged(Path) ? Before->Textures.Find(Key) : nullptr)
		{
			return Textures.Add(Key, *Kept).Get();
		}
		CountRead(Path);
		TArray<uint8> Bytes;
		if (!ReadFile(Path, Bytes, Why))
		{
			return nullptr;
		}
		UTexture2D* Made = MakePngTexture(Bytes, bSrgb, Why);
		if (Made)
		{
			Textures.Add(Key, TStrongObjectPtr<UTexture2D>(Made));
		}
		return Made;
	}

	UTextureLightProfile* FAssetSet::Profile(const FString& Path, FString& Why)
	{
		if (const TStrongObjectPtr<UTextureLightProfile>* Found = Profiles.Find(Path))
		{
			return Found->Get();
		}
		if (const TStrongObjectPtr<UTextureLightProfile>* Kept =
				Unchanged(Path) ? Before->Profiles.Find(Path) : nullptr)
		{
			return Profiles.Add(Path, *Kept).Get();
		}
		CountRead(Path);
		TArray<uint8> Bytes;
		if (!ReadFile(Path, Bytes, Why))
		{
			return nullptr;
		}
		UTextureLightProfile* Made = MakeIesTexture(Bytes, Why);
		if (Made)
		{
			Profiles.Add(Path, TStrongObjectPtr<UTextureLightProfile>(Made));
		}
		return Made;
	}

	TSharedPtr<const FMesh> FAssetSet::Mesh(const FString& Path, FString& Error)
	{
		if (const TSharedPtr<const FMesh>* Found = Meshes.Find(Path))
		{
			return *Found;
		}
		if (const TSharedPtr<const FMesh>* Kept = Unchanged(Path) ? Before->Meshes.Find(Path) : nullptr)
		{
			return Meshes.Add(Path, *Kept);
		}
		CountRead(Path);
		TArray<uint8> Bytes;
		if (!ReadFile(Path, Bytes, Error))
		{
			return nullptr;
		}
		const TSharedRef<FMesh> Made = MakeShared<FMesh>();
		if (!ReadGlb(Bytes, *Made, Error))
		{
			Error = FString::Printf(TEXT("%s: %s"), *Path, *Error);
			return nullptr;
		}
		return Meshes.Add(Path, Made);
	}

	const FModelSet* FAssetSet::ModelsBefore() const
	{
		return Before ? Before->Models.Get() : nullptr;
	}

	void FAssetSet::Finish(TSharedPtr<const FModelSet> InModels)
	{
		Models = MoveTemp(InModels);
		Before.Reset();
	}
}
