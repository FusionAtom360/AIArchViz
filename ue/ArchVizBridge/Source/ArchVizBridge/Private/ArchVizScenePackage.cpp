// SPDX-License-Identifier: MIT

#include "ArchVizScenePackage.h"

#include "Dom/JsonObject.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace ArchViz
{
	namespace
	{
		constexpr double NmPerCm = 1e7;
		constexpr double CmPerM = 100;

		using FObjects = TArray<TSharedPtr<FJsonObject>>;

		bool Fail(FString& Error, const FString& Why)
		{
			Error = Why;
			return false;
		}

		bool ParseObject(const FString& Json, TSharedPtr<FJsonObject>& Out)
		{
			const TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(Json);
			return FJsonSerializer::Deserialize(Reader, Out) && Out.IsValid();
		}

		/** The array `Field` of `Object`, every member an object. */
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

		/** Whether a path names a file inside the package folder. */
		bool Inside(const FString& Path)
		{
			return !Path.IsEmpty() && FPaths::IsRelative(Path) && !Path.StartsWith(TEXT("/")) &&
				!Path.StartsWith(TEXT("\\")) && !Path.Contains(TEXT(":")) && !Path.Contains(TEXT(".."));
		}

		/** A whole number from 0 up to 2^31 - 1; `Fallback` when absent. */
		bool Count(const FJsonObject& Object, const TCHAR* Field, int64& Out, int64 Fallback = -1)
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

		/** The bytes of accessor `Index`, tightly packed items of `ItemSize`. */
		bool AccessorBytes(const FObjects& Accessors, const FObjects& Views, TConstArrayView<uint8> Bin,
			int64 Index, const TCHAR* Type, int32 ComponentType, int64 ItemSize,
			const uint8*& Out, int64& OutCount)
		{
			if (!Accessors.IsValidIndex(static_cast<int32>(Index)))
			{
				return false;
			}
			const FJsonObject& Accessor = *Accessors[static_cast<int32>(Index)];
			FString FoundType;
			int64 FoundComponent = 0, View = 0, Offset = 0;
			if (!Accessor.TryGetStringField(TEXT("type"), FoundType) || FoundType != Type ||
				!Count(Accessor, TEXT("componentType"), FoundComponent) || FoundComponent != ComponentType ||
				!Count(Accessor, TEXT("count"), OutCount) || !Count(Accessor, TEXT("bufferView"), View) ||
				!Count(Accessor, TEXT("byteOffset"), Offset, 0) || !Views.IsValidIndex(static_cast<int32>(View)))
			{
				return false;
			}
			const FJsonObject& BufferView = *Views[static_cast<int32>(View)];
			int64 Start = 0, Length = 0;
			if (BufferView.HasField(TEXT("byteStride")) || !Count(BufferView, TEXT("byteOffset"), Start, 0) ||
				!Count(BufferView, TEXT("byteLength"), Length) || Start + Length > Bin.Num() ||
				Offset + OutCount * ItemSize > Length)
			{
				return false;
			}
			Out = Bin.GetData() + Start + Offset;
			return true;
		}

		bool Pair(const TSharedPtr<FJsonValue>& Value, double& X, double& Y)
		{
			const TArray<TSharedPtr<FJsonValue>>* At = nullptr;
			return Value->TryGetArray(At) && At->Num() == 2 && (*At)[0]->TryGetNumber(X) && (*At)[1]->TryGetNumber(Y);
		}

		/** `material_slots` and `collision` of an element; both may be absent. */
		bool ParseSolids(const FJsonObject& Object, FElement& Out)
		{
			const TSharedPtr<FJsonObject>* Slots = nullptr;
			if (Object.TryGetObjectField(TEXT("material_slots"), Slots))
			{
				for (const auto& Slot : (*Slots)->Values)
				{
					FString Material;
					if (!Slot.Value->TryGetString(Material))
					{
						return false;
					}
					Out.MaterialSlots.Add(FString(Slot.Key), Material);
				}
			}
			FObjects Prisms;
			if (Object.HasField(TEXT("collision")) && !Objects(Object, TEXT("collision"), Prisms))
			{
				return false;
			}
			for (const TSharedPtr<FJsonObject>& P : Prisms)
			{
				FPrism Prism;
				const TArray<TSharedPtr<FJsonValue>>* Outline = nullptr;
				double ZMin = 0, ZMax = 0;
				if (!P->TryGetArrayField(TEXT("outline"), Outline) || Outline->Num() < 3 ||
					!P->TryGetNumberField(TEXT("z_min"), ZMin) || !P->TryGetNumberField(TEXT("z_max"), ZMax))
				{
					return false;
				}
				for (const TSharedPtr<FJsonValue>& Corner : *Outline)
				{
					double X = 0, Y = 0;
					if (!Pair(Corner, X, Y))
					{
						return false;
					}
					const FVector At = WorldNmToUe(X, Y, 0);
					Prism.Outline.Add(FVector2D(At.X, At.Y));
				}
				Prism.ZMin = WorldNmToUe(0, 0, ZMin).Z;
				Prism.ZMax = WorldNmToUe(0, 0, ZMax).Z;
				Out.Collision.Add(MoveTemp(Prism));
			}
			return true;
		}

		bool ParseLight(const FJsonObject& Object, FLight& Out)
		{
			FString Kind;
			const TArray<TSharedPtr<FJsonValue>>* At = nullptr;
			double X = 0, Y = 0, Z = 0;
			if (!Object.TryGetStringField(TEXT("id"), Out.Id) || !Object.TryGetStringField(TEXT("kind"), Kind) ||
				!Object.TryGetNumberField(TEXT("lumens"), Out.Lumens) ||
				!Object.TryGetNumberField(TEXT("kelvin"), Out.Kelvin) ||
				!Object.TryGetArrayField(TEXT("position"), At) || At->Num() != 3 || !(*At)[0]->TryGetNumber(X) ||
				!(*At)[1]->TryGetNumber(Y) || !(*At)[2]->TryGetNumber(Z))
			{
				return false;
			}
			if (Kind == TEXT("point"))
			{
				Out.Kind = ELight::Point;
			}
			else if (Kind == TEXT("spot"))
			{
				Out.Kind = ELight::Spot;
			}
			else if (Kind == TEXT("rect"))
			{
				Out.Kind = ELight::Rect;
			}
			else
			{
				return false;
			}
			Out.Position = WorldNmToUe(X, Y, Z);
			// null without a profile.
			const TSharedPtr<FJsonObject>* Ies = nullptr;
			Out.bIes = Object.TryGetObjectField(TEXT("ies"), Ies);
			return true;
		}

		/** One row of `materials`. */
		bool ParseMaterial(const FJsonObject& Object, FMaterial& Out, FString& Error)
		{
			const TArray<TSharedPtr<FJsonValue>>* Color = nullptr;
			double Roughness = 0, Metallic = 0;
			if (!Object.TryGetStringField(TEXT("id"), Out.Id) || !Object.TryGetStringField(TEXT("name"), Out.Name) ||
				!Object.TryGetStringField(TEXT("fidelity"), Out.Fidelity) ||
				!Object.TryGetArrayField(TEXT("base_color"), Color) || Color->Num() != 3 ||
				!Object.TryGetNumberField(TEXT("roughness"), Roughness) ||
				!Object.TryGetNumberField(TEXT("metallic"), Metallic))
			{
				return Fail(Error, TEXT("scene.json: a material is incomplete"));
			}
			double Channels[3] = {};
			for (int32 I = 0; I < 3; ++I)
			{
				if (!(*Color)[I]->TryGetNumber(Channels[I]) || Channels[I] < 0 || Channels[I] > 255)
				{
					return Fail(Error, TEXT("scene.json: a material's base color is not three bytes"));
				}
			}
			Out.BaseColor = FColor(static_cast<uint8>(Channels[0]), static_cast<uint8>(Channels[1]),
				static_cast<uint8>(Channels[2]));
			Out.Roughness = static_cast<float>(Roughness / 1000);
			Out.Metallic = static_cast<float>(Metallic / 1000);

			// null without a tile size.
			const TSharedPtr<FJsonObject>* Tile = nullptr;
			if (Object.TryGetObjectField(TEXT("tile_size"), Tile))
			{
				double Width = 0, Height = 0;
				if (!(*Tile)->TryGetNumberField(TEXT("width"), Width) ||
					!(*Tile)->TryGetNumberField(TEXT("height"), Height) || !(Width > 0) || !(Height > 0))
				{
					return Fail(Error, TEXT("scene.json: a material's tile size is not two lengths"));
				}
				Out.bHasTile = true;
				Out.TileWidthCm = Width / NmPerCm;
				Out.TileHeightCm = Height / NmPerCm;
			}
			const TSharedPtr<FJsonObject>* Maps = nullptr;
			if (Object.TryGetObjectField(TEXT("textures"), Maps))
			{
				for (const auto& Map : (*Maps)->Values)
				{
					FString Path;
					if (!Map.Value->TryGetString(Path) || !Inside(Path))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: texture path of material '%s' leaves the package"), *Out.Name));
					}
					Out.Textures.Add(FString(Map.Key), Path);
				}
			}
			return true;
		}

		/** The variant slots, bookmarks and walk start; all may be absent. */
		bool ParseInteraction(const FJsonObject& Root, FScene& Out, FString& Error)
		{
			const TSharedPtr<FJsonObject>* Project = nullptr;
			if (Root.TryGetObjectField(TEXT("project"), Project))
			{
				(*Project)->TryGetStringField(TEXT("id"), Out.ProjectId);
			}

			FObjects Slots, Storeys, Bookmarks;
			if ((Root.HasField(TEXT("variant_slots")) && !Objects(Root, TEXT("variant_slots"), Slots)) ||
				(Root.HasField(TEXT("storeys")) && !Objects(Root, TEXT("storeys"), Storeys)) ||
				(Root.HasField(TEXT("camera_bookmarks")) && !Objects(Root, TEXT("camera_bookmarks"), Bookmarks)))
			{
				return Fail(Error, TEXT("scene.json: variant_slots, storeys or camera_bookmarks is not a list"));
			}
			for (const TSharedPtr<FJsonObject>& S : Slots)
			{
				FVariantSlot Slot;
				const TArray<TSharedPtr<FJsonValue>>* Options = nullptr;
				if (!S->TryGetStringField(TEXT("id"), Slot.Id) || !S->TryGetStringField(TEXT("owner"), Slot.Owner) ||
					!S->TryGetStringField(TEXT("kind"), Slot.Kind) ||
					!S->TryGetStringField(TEXT("selected"), Slot.Selected) ||
					!S->TryGetArrayField(TEXT("options"), Options))
				{
					return Fail(Error, TEXT("scene.json: a variant slot is incomplete"));
				}
				for (const TSharedPtr<FJsonValue>& Value : *Options)
				{
					FString Option;
					if (!Value->TryGetString(Option))
					{
						return Fail(Error, TEXT("scene.json: a variant option is not an id"));
					}
					Slot.Options.Add(MoveTemp(Option));
				}
				if ((Slot.Kind != TEXT("material") && Slot.Kind != TEXT("model") && Slot.Kind != TEXT("lighting")) ||
					!Slot.Options.Contains(Slot.Selected))
				{
					return Fail(Error, TEXT("scene.json: a variant slot's kind or selection is wrong"));
				}
				Out.VariantSlots.Add(MoveTemp(Slot));
			}
			Out.VariantSlots.Sort([](const FVariantSlot& A, const FVariantSlot& B) { return A.Id < B.Id; });

			TMap<FString, double> Elevations;
			for (const TSharedPtr<FJsonObject>& S : Storeys)
			{
				FString Id;
				double Elevation = 0;
				if (!S->TryGetStringField(TEXT("id"), Id) || !S->TryGetNumberField(TEXT("elevation"), Elevation))
				{
					return Fail(Error, TEXT("scene.json: a storey is incomplete"));
				}
				Elevations.Add(Id, Elevation);
			}
			for (const TSharedPtr<FJsonObject>& B : Bookmarks)
			{
				FBookmark Bookmark;
				FString Storey;
				double X = 0, Y = 0, Z = 0, Heading = 0;
				if (!B->TryGetStringField(TEXT("id"), Bookmark.Id) ||
					!B->TryGetStringField(TEXT("name"), Bookmark.Name) ||
					!B->TryGetStringField(TEXT("storey"), Storey) || !B->TryGetNumberField(TEXT("x"), X) ||
					!B->TryGetNumberField(TEXT("y"), Y) || !B->TryGetNumberField(TEXT("z"), Z) ||
					!B->TryGetNumberField(TEXT("heading_millidegrees"), Heading) || !Elevations.Contains(Storey))
				{
					return Fail(Error, TEXT("scene.json: a camera bookmark is incomplete"));
				}
				Bookmark.Eye = WorldNmToUe(X, Y, Z);
				Bookmark.FloorZ = WorldNmToUe(0, 0, Elevations[Storey]).Z;
				// Counterclockwise from east in plan; UE's yaw turns the other way.
				Bookmark.Yaw = -Heading / 1000;
				Out.Bookmarks.Add(MoveTemp(Bookmark));
			}
			Out.Bookmarks.Sort([](const FBookmark& A, const FBookmark& B) {
				const int32 Names = A.Name.Compare(B.Name, ESearchCase::CaseSensitive);
				return Names != 0 ? Names < 0 : A.Id < B.Id;
			});
			// null without one.
			Root.TryGetStringField(TEXT("default_walk_start"), Out.WalkStart);
			return true;
		}

		uint32 ReadU32(const uint8* At)
		{
			return At[0] | (At[1] << 8) | (At[2] << 16) | (static_cast<uint32>(At[3]) << 24);
		}
	}

	FVector WorldNmToUe(double X, double Y, double Z)
	{
		return FVector(X / NmPerCm, -Y / NmPerCm, Z / NmPerCm);
	}

	bool ParseScene(const FString& Json, FScene& Out, FString& Error)
	{
		Out = FScene();
		TSharedPtr<FJsonObject> Root;
		if (!ParseObject(Json, Root))
		{
			return Fail(Error, TEXT("scene.json is not a JSON object"));
		}
		double Version = 0;
		FString Unit;
		const TSharedPtr<FJsonObject>* Frame = nullptr;
		FString Handedness;
		if (!Root->TryGetNumberField(TEXT("schema_version"), Version) || Version != 1)
		{
			return Fail(Error, TEXT("scene.json: schema_version is not 1"));
		}
		if (!Root->TryGetStringField(TEXT("unit"), Unit) || Unit != TEXT("nanometer") ||
			!Root->TryGetObjectField(TEXT("coordinate_system"), Frame) ||
			!(*Frame)->TryGetStringField(TEXT("handedness"), Handedness) || Handedness != TEXT("right"))
		{
			return Fail(Error, TEXT("scene.json: not right-handed nanometers"));
		}

		FObjects Fiducials, Elements;
		if (!Objects(*Root, TEXT("fiducials"), Fiducials) || !Objects(*Root, TEXT("elements"), Elements))
		{
			return Fail(Error, TEXT("scene.json: fiducials or elements is missing"));
		}
		for (const TSharedPtr<FJsonObject>& F : Fiducials)
		{
			FFiducial Fiducial;
			double X = 0, Y = 0, Z = 0;
			if (!F->TryGetStringField(TEXT("name"), Fiducial.Name) || !F->TryGetNumberField(TEXT("x"), X) ||
				!F->TryGetNumberField(TEXT("y"), Y) || !F->TryGetNumberField(TEXT("z"), Z))
			{
				return Fail(Error, TEXT("scene.json: a fiducial is incomplete"));
			}
			Fiducial.Position = WorldNmToUe(X, Y, Z);
			Out.Fiducials.Add(MoveTemp(Fiducial));
		}
		for (const TSharedPtr<FJsonObject>& E : Elements)
		{
			FElement Element;
			const TArray<TSharedPtr<FJsonValue>>* At = nullptr;
			double X = 0, Y = 0, Z = 0;
			if (!E->TryGetStringField(TEXT("id"), Element.Id) || !E->TryGetStringField(TEXT("kind"), Element.Kind) ||
				!E->TryGetArrayField(TEXT("translation"), At) || At->Num() != 3 || !(*At)[0]->TryGetNumber(X) ||
				!(*At)[1]->TryGetNumber(Y) || !(*At)[2]->TryGetNumber(Z))
			{
				return Fail(Error, TEXT("scene.json: an element is incomplete"));
			}
			// "mesh" is null for an element with nothing to draw.
			if (E->TryGetStringField(TEXT("mesh"), Element.Mesh) && !Inside(Element.Mesh))
			{
				return Fail(Error, FString::Printf(TEXT("scene.json: mesh path '%s' leaves the package"), *Element.Mesh));
			}
			Element.Translation = WorldNmToUe(X, Y, Z);
			// Both null for most elements.
			E->TryGetStringField(TEXT("label"), Element.Label);
			const TSharedPtr<FJsonObject>* Occurrence = nullptr;
			FString Fidelity;
			if (E->TryGetObjectField(TEXT("occurrence"), Occurrence))
			{
				Element.bGenerated =
					(*Occurrence)->TryGetStringField(TEXT("fidelity"), Fidelity) && Fidelity == TEXT("generated");
				(*Occurrence)->TryGetStringField(TEXT("element_type"), Element.ElementType);
			}
			if (!ParseSolids(*E, Element))
			{
				return Fail(Error, TEXT("scene.json: an element's material slots or collision are malformed"));
			}
			Out.Elements.Add(MoveTemp(Element));
		}
		FObjects Lights;
		if (Root->HasField(TEXT("lights")) && !Objects(*Root, TEXT("lights"), Lights))
		{
			return Fail(Error, TEXT("scene.json: lights is not a list"));
		}
		for (const TSharedPtr<FJsonObject>& L : Lights)
		{
			FLight Light;
			if (!ParseLight(*L, Light))
			{
				return Fail(Error, TEXT("scene.json: a light is incomplete"));
			}
			Out.Lights.Add(MoveTemp(Light));
		}
		FObjects Materials;
		if (Root->HasField(TEXT("materials")) && !Objects(*Root, TEXT("materials"), Materials))
		{
			return Fail(Error, TEXT("scene.json: materials is not a list"));
		}
		for (const TSharedPtr<FJsonObject>& M : Materials)
		{
			FMaterial Material;
			if (!ParseMaterial(*M, Material, Error))
			{
				return false;
			}
			Out.Materials.Add(MoveTemp(Material));
		}
		FObjects Proposed;
		if (Root->HasField(TEXT("proposed_items")) && !Objects(*Root, TEXT("proposed_items"), Proposed))
		{
			return Fail(Error, TEXT("scene.json: proposed_items is not a list"));
		}
		for (const TSharedPtr<FJsonObject>& P : Proposed)
		{
			FProposed Item;
			if (!P->TryGetStringField(TEXT("field"), Item.Field) ||
				(!P->TryGetStringField(TEXT("label"), Item.Subject) &&
					!P->TryGetStringField(TEXT("collection"), Item.Subject)))
			{
				return Fail(Error, TEXT("scene.json: a Proposed item is incomplete"));
			}
			// A material has no label: its name says which.
			FString Entity;
			if (Item.Subject == TEXT("materials") && P->TryGetStringField(TEXT("entity"), Entity))
			{
				if (const FMaterial* Named = Out.Materials.FindByPredicate(
						[&](const FMaterial& M) { return M.Id == Entity; }))
				{
					Item.Subject = Named->Name;
				}
			}
			// null for a value with no default.
			P->TryGetStringField(TEXT("proposed_display"), Item.Display);
			Out.Proposed.Add(MoveTemp(Item));
		}
		return ParseInteraction(*Root, Out, Error);
	}

	TArray<FString> ProposedList(const FScene& Scene)
	{
		TArray<FString> Out;
		for (const FProposed& Item : Scene.Proposed)
		{
			const FString Field = Item.Field.RightChop(1).Replace(TEXT("/"), TEXT(" ")).Replace(TEXT("_"), TEXT(" "));
			Out.Add(FString::Printf(TEXT("%s %s: %s"), *Item.Subject, *Field,
				Item.Display.IsEmpty() ? TEXT("not set") : *Item.Display));
		}
		const auto Name = [](const FElement& Element) -> const FString& {
			return Element.Label.IsEmpty() ? Element.Id : Element.Label;
		};
		for (const FElement& Element : Scene.Elements)
		{
			if (Element.bGenerated)
			{
				Out.Add(FString::Printf(TEXT("%s model: Generated"), *Name(Element)));
			}
		}
		for (const FMaterial& Material : Scene.Materials)
		{
			if (Material.Fidelity == TEXT("generated"))
			{
				Out.Add(FString::Printf(TEXT("%s material: Generated"), *Material.Name));
			}
		}
		for (const FLight& Light : Scene.Lights)
		{
			if (!Light.bIes)
			{
				continue;
			}
			const FElement* Fixture = Scene.Elements.FindByPredicate(
				[&](const FElement& Element) { return Element.Id == Light.Id; });
			Out.Add(FString::Printf(TEXT("%s IES profile: not applied"), Fixture ? *Name(*Fixture) : *Light.Id));
		}
		return Out;
	}

	bool ReadGlb(TConstArrayView<uint8> Bytes, FMesh& Out, FString& Error)
	{
		Out = FMesh();
		const int64 Size = Bytes.Num();
		const uint8* Data = Bytes.GetData();
		if (Size < 20 || FMemory::Memcmp(Data, "glTF", 4) != 0 || ReadU32(Data + 4) != 2 ||
			ReadU32(Data + 8) != Size || FMemory::Memcmp(Data + 16, "JSON", 4) != 0)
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
		const TConstArrayView<uint8> Bin(Data + BinHeader + 8, static_cast<int32>(ReadU32(Data + BinHeader)));

		const FUTF8ToTCHAR Text(reinterpret_cast<const ANSICHAR*>(Data + 20), static_cast<int32>(JsonLength));
		TSharedPtr<FJsonObject> Root;
		FObjects Meshes, Accessors, Views;
		if (!ParseObject(FString(Text.Length(), Text.Get()), Root) || !Objects(*Root, TEXT("meshes"), Meshes) ||
			!Objects(*Root, TEXT("accessors"), Accessors) || !Objects(*Root, TEXT("bufferViews"), Views))
		{
			return Fail(Error, TEXT("GLB JSON has no meshes, accessors or bufferViews"));
		}

		for (const TSharedPtr<FJsonObject>& Mesh : Meshes)
		{
			FObjects Primitives;
			if (!Objects(*Mesh, TEXT("primitives"), Primitives))
			{
				return Fail(Error, TEXT("GLB mesh has no primitives"));
			}
			for (const TSharedPtr<FJsonObject>& Primitive : Primitives)
			{
				const TSharedPtr<FJsonObject>* Attributes = nullptr;
				int64 Position = 0, Index = 0, VertexCount = 0, IndexCount = 0;
				const uint8* Vertices = nullptr;
				const uint8* Indices = nullptr;
				if (!Primitive->TryGetObjectField(TEXT("attributes"), Attributes) ||
					!Count(**Attributes, TEXT("POSITION"), Position) || !Count(*Primitive, TEXT("indices"), Index) ||
					!AccessorBytes(Accessors, Views, Bin, Position, TEXT("VEC3"), 5126, 12, Vertices, VertexCount) ||
					!AccessorBytes(Accessors, Views, Bin, Index, TEXT("SCALAR"), 5125, 4, Indices, IndexCount) ||
					IndexCount % 3 != 0)
				{
					return Fail(Error, TEXT("GLB primitive is not float positions with uint32 triangle indices"));
				}
				const int32 First = Out.Positions.Num();
				for (int64 I = 0; I < VertexCount; ++I)
				{
					float P[3];
					FMemory::Memcpy(P, Vertices + I * 12, sizeof(P));
					Out.Positions.Add(FVector(P[0], P[2], P[1]) * CmPerM);
				}
				for (int64 I = 0; I < IndexCount; ++I)
				{
					const uint32 V = ReadU32(Indices + I * 4);
					if (V >= VertexCount)
					{
						return Fail(Error, TEXT("GLB index is past the vertices"));
					}
					Out.Indices.Add(First + static_cast<int32>(V));
				}
			}
		}
		return true;
	}
}
