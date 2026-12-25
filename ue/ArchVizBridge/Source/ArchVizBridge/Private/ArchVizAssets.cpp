// SPDX-License-Identifier: MIT

#include "ArchVizAssets.h"

#include "ArchVizRuntime.h"
#include "ArchVizScenePackage.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace ArchViz
{
	FAssetSet::FAssetSet(const FString& PackageDir, TSharedPtr<const FAssetSet> InBefore)
		: Dir(PackageDir), Before(MoveTemp(InBefore))
	{
		TArray<FString> Lines;
		FFileHelper::LoadFileToStringArray(Lines, *(Dir / TEXT("manifest.sha256")));
		for (const FString& Line : Lines)
		{
			FString Hash, Path;
			if (Line.Split(TEXT("  "), &Hash, &Path))
			{
				Hashes.Add(Path, Hash);
			}
		}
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
		UTexture2D* Made = ReadPngTexture(Dir / Path, bSrgb, Why);
		if (Made)
		{
			Textures.Add(Key, TStrongObjectPtr<UTexture2D>(Made));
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
		if (!FFileHelper::LoadFileToArray(Bytes, *(Dir / Path)))
		{
			Error = FString::Printf(TEXT("cannot read %s"), *Path);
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
