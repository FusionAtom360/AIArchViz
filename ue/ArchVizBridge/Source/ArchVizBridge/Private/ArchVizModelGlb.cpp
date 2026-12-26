// SPDX-License-Identifier: MIT

#include "ArchVizModel.h"

#include "Dom/JsonObject.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace ArchViz
{
	namespace
	{
		constexpr double CmPerM = 100;
		constexpr int32 Float = 5126;
		constexpr int32 UnsignedInt = 5125;
		const TCHAR* const EmissiveStrength = TEXT("KHR_materials_emissive_strength");

		using FObjects = TArray<TSharedPtr<FJsonObject>>;

		bool Fail(FString& Error, const TCHAR* Why)
		{
			Error = Why;
			return false;
		}

		uint32 ReadU32(const uint8* At)
		{
			return At[0] | (At[1] << 8) | (At[2] << 16) | (static_cast<uint32>(At[3]) << 24);
		}

		bool Objects(const FJsonObject& Object, const TCHAR* Field, FObjects& Out)
		{
			const TArray<TSharedPtr<FJsonValue>>* Values = nullptr;
			if (!Object.TryGetArrayField(Field, Values))
			{
				return false;
			}
			for (const TSharedPtr<FJsonValue>& Value : *Values)
			{
				const TSharedPtr<FJsonObject>* Member = nullptr;
				if (!Value->TryGetObject(Member))
				{
					return false;
				}
				Out.Add(*Member);
			}
			return true;
		}

		/** A whole number from 0 up to 2^31 - 1; `Fallback` when absent. */
		bool Whole(const FJsonObject& Object, const TCHAR* Field, int64& Out, int64 Fallback = -1)
		{
			double Value = static_cast<double>(Fallback);
			if (!Object.TryGetNumberField(Field, Value) && Fallback < 0)
			{
				return false;
			}
			if (!(Value >= 0 && Value <= MAX_int32) || Value != FMath::FloorToDouble(Value))
			{
				return false;
			}
			Out = static_cast<int64>(Value);
			return true;
		}

		/** The tightly packed items of accessor `Index`. */
		struct FAccessors
		{
			FObjects Accessors;
			FObjects Views;
			TConstArrayView<uint8> Bin;

			bool Get(int64 Index, const TCHAR* Type, int32 Component, int64 ItemSize, const uint8*& Out, int64& Count) const
			{
				if (!Accessors.IsValidIndex(static_cast<int32>(Index)))
				{
					return false;
				}
				const FJsonObject& Accessor = *Accessors[static_cast<int32>(Index)];
				FString FoundType;
				int64 FoundComponent = 0, View = 0, Offset = 0;
				if (!Accessor.TryGetStringField(TEXT("type"), FoundType) || FoundType != Type ||
					!Whole(Accessor, TEXT("componentType"), FoundComponent) || FoundComponent != Component ||
					!Whole(Accessor, TEXT("count"), Count) || !Whole(Accessor, TEXT("bufferView"), View) ||
					!Whole(Accessor, TEXT("byteOffset"), Offset, 0) || !Views.IsValidIndex(static_cast<int32>(View)))
				{
					return false;
				}
				const FJsonObject& BufferView = *Views[static_cast<int32>(View)];
				int64 Start = 0, Length = 0;
				if (BufferView.HasField(TEXT("byteStride")) || !Whole(BufferView, TEXT("byteOffset"), Start, 0) ||
					!Whole(BufferView, TEXT("byteLength"), Length) || Start + Length > Bin.Num() ||
					Offset + Count * ItemSize > Length)
				{
					return false;
				}
				Out = Bin.GetData() + Start + Offset;
				return true;
			}
		};

		FVector ToUe(const float* P)
		{
			return FVector(P[0], P[2], P[1]);
		}

		/** The file a texture slot of a material names, relative to the model; empty without one. */
		bool TextureFile(const FJsonObject& Holder, const TCHAR* Slot, const FObjects& Textures, const FObjects& Images,
			FString& Out, FString& Error)
		{
			const TSharedPtr<FJsonObject>* Info = nullptr;
			if (!Holder.TryGetObjectField(Slot, Info))
			{
				return true;
			}
			int64 Index = 0, Source = 0;
			FString Uri;
			if (!Whole(**Info, TEXT("index"), Index) || !Textures.IsValidIndex(static_cast<int32>(Index)) ||
				!Whole(*Textures[static_cast<int32>(Index)], TEXT("source"), Source) ||
				!Images.IsValidIndex(static_cast<int32>(Source)) ||
				!Images[static_cast<int32>(Source)]->TryGetStringField(TEXT("uri"), Uri))
			{
				return Fail(Error, TEXT("a texture of the model names no image file"));
			}
			// A file beside the model, never outside the package.
			if (Uri.IsEmpty() || Uri.StartsWith(TEXT("/")) || Uri.StartsWith(TEXT("\\")) || Uri.Contains(TEXT(":")) ||
				Uri.Contains(TEXT("..")) || Uri.StartsWith(TEXT("data")))
			{
				return Fail(Error, TEXT("a texture of the model leaves the package"));
			}
			Out = Uri;
			return true;
		}

		/** A material's emission and alpha (T-630). */
		bool ReadFinish(const FJsonObject& Source, const FObjects& Textures, const FObjects& Images,
			FModelMaterial& Out, FString& Error)
		{
			const TArray<TSharedPtr<FJsonValue>>* Factor = nullptr;
			if (Source.TryGetArrayField(TEXT("emissiveFactor"), Factor))
			{
				double C[3] = {};
				for (int32 I = 0; I < 3 && I < Factor->Num(); ++I)
				{
					(*Factor)[I]->TryGetNumber(C[I]);
				}
				double Strength = 1;
				const TSharedPtr<FJsonObject>* Extensions = nullptr;
				const TSharedPtr<FJsonObject>* Stronger = nullptr;
				if (Source.TryGetObjectField(TEXT("extensions"), Extensions) &&
					(*Extensions)->TryGetObjectField(EmissiveStrength, Stronger))
				{
					(*Stronger)->TryGetNumberField(TEXT("emissiveStrength"), Strength);
				}
				const auto Given = [&](double V) {
					return static_cast<float>(FMath::Clamp(V, 0.0, 1.0) * FMath::Clamp(Strength, 0.0, 1000.0));
				};
				Out.Emissive = FLinearColor(Given(C[0]), Given(C[1]), Given(C[2]));
			}
			FString Mode;
			Source.TryGetStringField(TEXT("alphaMode"), Mode);
			Out.Alpha = Mode == TEXT("MASK") ? EModelAlpha::Mask
				: Mode == TEXT("BLEND")      ? EModelAlpha::Blend
											 : EModelAlpha::Opaque;
			double Cutoff = 0.5;
			Source.TryGetNumberField(TEXT("alphaCutoff"), Cutoff);
			Out.Cutoff = static_cast<float>(Cutoff);
			return TextureFile(Source, TEXT("emissiveTexture"), Textures, Images, Out.EmissiveFile, Error);
		}

		/** Whether the file uses no extension but the emissive strength. */
		bool KnownExtensions(const FJsonObject& Root)
		{
			const TArray<TSharedPtr<FJsonValue>>* Used = nullptr;
			if (Root.TryGetArrayField(TEXT("extensionsUsed"), Used))
			{
				for (const TSharedPtr<FJsonValue>& Name : *Used)
				{
					FString Text;
					if (!Name->TryGetString(Text) || Text != EmissiveStrength)
					{
						return false;
					}
				}
			}
			return !Root.HasField(TEXT("extensionsRequired"));
		}

		bool ReadMaterial(const FJsonObject& Source, const FObjects& Textures, const FObjects& Images,
			FModelMaterial& Out, FString& Error)
		{
			const TSharedPtr<FJsonObject>* Pbr = nullptr;
			if (!Source.TryGetObjectField(TEXT("pbrMetallicRoughness"), Pbr))
			{
				return Fail(Error, TEXT("a material has no metallic-roughness set"));
			}
			Source.TryGetStringField(TEXT("name"), Out.Name);
			const TArray<TSharedPtr<FJsonValue>>* Color = nullptr;
			if ((*Pbr)->TryGetArrayField(TEXT("baseColorFactor"), Color))
			{
				double C[4] = { 1, 1, 1, 1 };
				for (int32 I = 0; I < 4 && I < Color->Num(); ++I)
				{
					(*Color)[I]->TryGetNumber(C[I]);
				}
				Out.BaseColor = FLinearColor(C[0], C[1], C[2], C[3]);
			}
			if (!ReadFinish(Source, Textures, Images, Out, Error))
			{
				return false;
			}
			double Value = 1;
			Out.Metallic = (*Pbr)->TryGetNumberField(TEXT("metallicFactor"), Value) ? static_cast<float>(Value) : 1.f;
			Value = 1;
			Out.Roughness = (*Pbr)->TryGetNumberField(TEXT("roughnessFactor"), Value) ? static_cast<float>(Value) : 1.f;
			return TextureFile(**Pbr, TEXT("baseColorTexture"), Textures, Images, Out.BaseColorFile, Error) &&
				TextureFile(**Pbr, TEXT("metallicRoughnessTexture"), Textures, Images, Out.MetallicRoughnessFile, Error) &&
				TextureFile(Source, TEXT("normalTexture"), Textures, Images, Out.NormalFile, Error) &&
				TextureFile(Source, TEXT("occlusionTexture"), Textures, Images, Out.OcclusionFile, Error);
		}

		bool ReadPrimitive(const FJsonObject& Primitive, const FAccessors& Data, int32 MaterialCount,
			FModelSection& Out, FString& Error)
		{
			const TSharedPtr<FJsonObject>* Attributes = nullptr;
			int64 Position = 0, Normal = 0, Uv = 0, Index = 0, Material = 0;
			if (!Primitive.TryGetObjectField(TEXT("attributes"), Attributes) ||
				!Whole(**Attributes, TEXT("POSITION"), Position) || !Whole(**Attributes, TEXT("NORMAL"), Normal) ||
				!Whole(**Attributes, TEXT("TEXCOORD_0"), Uv) || !Whole(Primitive, TEXT("indices"), Index) ||
				!Whole(Primitive, TEXT("material"), Material) || Material >= MaterialCount)
			{
				return Fail(Error, TEXT("a primitive lacks positions, normals, texture coordinates, indices or a material"));
			}
			const uint8 *Positions = nullptr, *Normals = nullptr, *Uvs = nullptr, *Indices = nullptr;
			int64 Count = 0, NormalCount = 0, UvCount = 0, IndexCount = 0;
			if (!Data.Get(Position, TEXT("VEC3"), Float, 12, Positions, Count) ||
				!Data.Get(Normal, TEXT("VEC3"), Float, 12, Normals, NormalCount) ||
				!Data.Get(Uv, TEXT("VEC2"), Float, 8, Uvs, UvCount) ||
				!Data.Get(Index, TEXT("SCALAR"), UnsignedInt, 4, Indices, IndexCount) || NormalCount != Count ||
				UvCount != Count || IndexCount % 3 != 0)
			{
				return Fail(Error, TEXT("a primitive is not float vertex data with uint32 triangle indices"));
			}
			Out.Material = static_cast<int32>(Material);
			for (int64 I = 0; I < Count; ++I)
			{
				float P[3], N[3], T[2];
				FMemory::Memcpy(P, Positions + I * 12, sizeof(P));
				FMemory::Memcpy(N, Normals + I * 12, sizeof(N));
				FMemory::Memcpy(T, Uvs + I * 8, sizeof(T));
				Out.Positions.Add(ToUe(P) * CmPerM);
				Out.Normals.Add(ToUe(N).GetSafeNormal());
				Out.Uvs.Add(FVector2D(T[0], T[1]));
			}
			for (int64 I = 0; I < IndexCount; ++I)
			{
				const uint32 V = ReadU32(Indices + I * 4);
				if (V >= Count)
				{
					return Fail(Error, TEXT("an index is past the vertices"));
				}
				Out.Indices.Add(static_cast<int32>(V));
			}
			return true;
		}
	}

	bool ReadModelGlb(TConstArrayView<uint8> Bytes, FModel& Out, FString& Error)
	{
		Out = FModel();
		const int64 Size = Bytes.Num();
		const uint8* Data = Bytes.GetData();
		if (Size < 20 || FMemory::Memcmp(Data, "glTF", 4) != 0 || ReadU32(Data + 4) != 2 || ReadU32(Data + 8) != Size ||
			FMemory::Memcmp(Data + 16, "JSON", 4) != 0)
		{
			return Fail(Error, TEXT("not a glTF 2.0 binary file"));
		}
		const int64 JsonLength = ReadU32(Data + 12);
		const int64 BinHeader = 20 + JsonLength;
		if (BinHeader + 8 > Size || FMemory::Memcmp(Data + BinHeader + 4, "BIN\0", 4) != 0 ||
			BinHeader + 8 + ReadU32(Data + BinHeader) > Size)
		{
			return Fail(Error, TEXT("GLB chunks do not fit the file"));
		}
		FAccessors Accessors;
		Accessors.Bin = TConstArrayView<uint8>(Data + BinHeader + 8, static_cast<int32>(ReadU32(Data + BinHeader)));

		const FUTF8ToTCHAR Text(reinterpret_cast<const ANSICHAR*>(Data + 20), static_cast<int32>(JsonLength));
		TSharedPtr<FJsonObject> Root;
		const TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(FString(Text.Length(), Text.Get()));
		FObjects Meshes, Nodes, Materials, Textures, Images;
		if (!FJsonSerializer::Deserialize(Reader, Root) || !Root.IsValid() || !Objects(*Root, TEXT("meshes"), Meshes) ||
			!Objects(*Root, TEXT("nodes"), Nodes) || !Objects(*Root, TEXT("materials"), Materials) ||
			!Objects(*Root, TEXT("accessors"), Accessors.Accessors) ||
			!Objects(*Root, TEXT("bufferViews"), Accessors.Views))
		{
			return Fail(Error, TEXT("the model has no meshes, nodes, materials, accessors or bufferViews"));
		}
		// Textures are absent from a model without any.
		if ((Root->HasField(TEXT("textures")) && !Objects(*Root, TEXT("textures"), Textures)) ||
			(Root->HasField(TEXT("images")) && !Objects(*Root, TEXT("images"), Images)))
		{
			return Fail(Error, TEXT("the model's textures or images are not lists"));
		}
		// The stored form has node transforms applied, and no extension.
		if (Meshes.Num() != 1 || Nodes.Num() != 1 || !KnownExtensions(*Root) || Nodes[0]->HasField(TEXT("matrix")) ||
			Nodes[0]->HasField(TEXT("translation")) || Nodes[0]->HasField(TEXT("rotation")) ||
			Nodes[0]->HasField(TEXT("scale")) || Nodes[0]->HasField(TEXT("children")))
		{
			return Fail(Error, TEXT("the model is not in the stored form: one node and mesh, no transform or extension"));
		}
		for (const TSharedPtr<FJsonObject>& Source : Materials)
		{
			FModelMaterial Material;
			if (!ReadMaterial(*Source, Textures, Images, Material, Error))
			{
				return false;
			}
			Out.Materials.Add(MoveTemp(Material));
		}
		FObjects Primitives;
		if (!Objects(*Meshes[0], TEXT("primitives"), Primitives) || Primitives.IsEmpty())
		{
			return Fail(Error, TEXT("the model's mesh has no primitives"));
		}
		for (const TSharedPtr<FJsonObject>& Primitive : Primitives)
		{
			FModelSection Section;
			if (!ReadPrimitive(*Primitive, Accessors, Out.Materials.Num(), Section, Error))
			{
				return false;
			}
			Out.Bounds += FBox(Section.Positions);
			Out.Sections.Add(MoveTemp(Section));
		}
		return true;
	}
}
